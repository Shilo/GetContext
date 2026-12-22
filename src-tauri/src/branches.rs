use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use getcontext_core::git::Git;
use getcontext_core::git::branches::{BranchError, BranchList, CommitLine, DeletedBranch, Seen};
use getcontext_core::git::write::CheckoutState;
use getcontext_core::store::Store;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::catalog::{checkout_key, for_checkout, for_checkout_write, shown_path, watch_sources};
use super::review::{blocking, string_error};

/// The settings of branches deleted in this run, such as their upstreams, by
/// repository, name and commit.
type Deleted = HashMap<(PathBuf, String, String), DeletedBranch>;
static DELETED: LazyLock<Mutex<Deleted>> = LazyLock::new(Mutex::default);

/// The sentence for the user. Two problems carry a prefix and JSON, because
/// the UI offers a way on: `blocked:` and `unmerged:`.
fn branch_error(error: BranchError) -> String {
    #[derive(Serialize)]
    struct Blocked {
        message: String,
        files: Vec<String>,
    }
    #[derive(Serialize)]
    struct Unmerged {
        message: String,
        commits: Vec<CommitLine>,
        more: bool,
    }
    let message = error.to_string();
    let detail = match error {
        BranchError::Blocked { files } => {
            serde_json::to_string(&Blocked { message, files }).map(|json| format!("blocked:{json}"))
        }
        BranchError::Unmerged { commits, more, .. } => serde_json::to_string(&Unmerged {
            message,
            commits,
            more,
        })
        .map(|json| format!("unmerged:{json}")),
        _ => return message,
    };
    detail.expect("Branch problems serialize")
}

/// Runs one branch action in the checkout, if it still is what the user saw.
async fn change(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    action: impl FnOnce(&Git, &CheckoutState) -> Result<(), BranchError> + Send + 'static,
) -> Result<(), String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let state = git
                .seen_state(&checkout.root, &seen)
                .map_err(string_error)?;
            action(git, &state).map_err(branch_error)
        })
    })
    .await
}

#[tauri::command]
pub async fn branches(app: AppHandle, checkout_id: String) -> Result<BranchList, String> {
    blocking(move || {
        let (mut list, common_dir) = for_checkout(&app, &checkout_id, |git, checkout| {
            Ok((
                git.branches(&checkout.root).map_err(string_error)?,
                checkout.common_dir.clone(),
            ))
        })?;
        let (_, sources) = {
            let store = app.state::<Mutex<Store>>();
            let store = store.lock().map_err(|_| "App state is unavailable")?;
            watch_sources(&store)?
        };
        let places: HashMap<String, (String, bool)> = sources
            .iter()
            .filter(|source| source.inventory.selected.common_dir == common_dir)
            .flat_map(|source| {
                let inventory = &source.inventory;
                inventory.worktrees.iter().map(|tree| {
                    (
                        shown_path(&tree.path),
                        (checkout_key(inventory, tree), tree.is_main),
                    )
                })
            })
            .collect();
        for branch in &mut list.local {
            if let Some((id, main)) = branch.checkout_path.as_ref().and_then(|at| places.get(at)) {
                branch.checkout_id = Some(id.clone());
                branch.main = *main;
            }
        }
        Ok(list)
    })
    .await
}

#[tauri::command]
pub async fn switch_branch(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    name: String,
) -> Result<(), String> {
    change(app, checkout_id, seen, move |git, state| {
        git.switch_branch(state, &name)
    })
    .await
}

#[tauri::command]
pub async fn create_branch(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    name: String,
    start: Option<String>,
    switch_to: bool,
) -> Result<(), String> {
    change(app, checkout_id, seen, move |git, state| {
        git.create_branch(state, &name, start.as_deref(), switch_to)
    })
    .await
}

#[tauri::command]
pub async fn check_out_remote_branch(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    remote: String,
    name: String,
) -> Result<(), String> {
    change(app, checkout_id, seen, move |git, state| {
        git.check_out_remote_branch(state, &remote, &name)
    })
    .await
}

#[tauri::command]
pub async fn rename_branch(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    name: String,
    new_name: String,
) -> Result<(), String> {
    change(app, checkout_id, seen, move |git, state| {
        git.rename_branch(state, &name, &new_name)
    })
    .await
}

#[derive(Serialize)]
pub struct Restore {
    name: String,
    oid: String,
}

#[derive(Serialize)]
pub struct Deletion {
    restore: Restore,
}

#[tauri::command]
pub async fn delete_branch(
    app: AppHandle,
    checkout_id: String,
    name: String,
    expected_oid: String,
    even_if_unmerged: bool,
) -> Result<Deletion, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let deleted = git
                .delete_branch(&checkout.root, &name, &expected_oid, even_if_unmerged)
                .map_err(branch_error)?;
            let restore = Restore {
                name: deleted.name.clone(),
                oid: deleted.oid.clone(),
            };
            DELETED
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .insert((checkout.common_dir.clone(), name, expected_oid), deleted);
            Ok(Deletion { restore })
        })
    })
    .await
}

#[tauri::command]
pub async fn restore_branch(
    app: AppHandle,
    checkout_id: String,
    name: String,
    oid: String,
) -> Result<(), String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let key = (checkout.common_dir.clone(), name.clone(), oid.clone());
            let deleted = DELETED
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get(&key)
                .cloned()
                .unwrap_or(DeletedBranch {
                    name,
                    oid,
                    settings: Vec::new(),
                });
            git.restore_branch(&checkout.root, &deleted)
                .map_err(branch_error)
        })
    })
    .await
}

#[derive(Serialize)]
pub struct NameCheck {
    problem: Option<String>,
}

#[tauri::command]
pub async fn check_branch_name(
    app: AppHandle,
    checkout_id: String,
    name: String,
) -> Result<NameCheck, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.check_branch_name(&checkout.root, &name)
                .map(|problem| NameCheck { problem })
                .map_err(branch_error)
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn problems_with_a_way_on_carry_their_details() {
        let blocked = branch_error(BranchError::Blocked {
            files: vec!["a \"b\".txt".into()],
        });
        let json: serde_json::Value =
            serde_json::from_str(blocked.strip_prefix("blocked:").unwrap()).unwrap();
        assert_eq!(json["files"][0], "a \"b\".txt");
        assert!(
            json["message"]
                .as_str()
                .unwrap()
                .contains("nothing changed")
        );
        let unmerged = branch_error(BranchError::Unmerged {
            name: "feat".into(),
            commits: vec![CommitLine {
                oid: "1".into(),
                subject: "work".into(),
            }],
            more: true,
        });
        let json: serde_json::Value =
            serde_json::from_str(unmerged.strip_prefix("unmerged:").unwrap()).unwrap();
        assert_eq!(json["commits"][0]["subject"], "work");
        assert_eq!(json["more"], true);
        assert_eq!(branch_error(BranchError::Refused("No.".into())), "No.");
    }
}
