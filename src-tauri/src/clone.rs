use serde::Serialize;
use tauri::{AppHandle, ipc::Channel};

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneProgress {
    Finishing,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum CloneOutcome {
    Complete {
        root: getcontext_core::store::Root,
        repository: super::catalog::Repository,
    },
    #[cfg(windows)]
    Failed {
        problem: getcontext_core::git::clone::CloneProblem,
        path: Option<String>,
        remaining: Option<String>,
        downloaded: bool,
    },
    Unlisted {
        path: String,
    },
}

#[tauri::command]
pub async fn clone_repository(
    app: AppHandle,
    remote: String,
    parent: String,
    name: String,
    progress: Channel<CloneProgress>,
) -> Result<CloneOutcome, String> {
    #[cfg(windows)]
    {
        use super::{catalog, live};
        use std::path::Path;
        use tauri::Manager;

        tauri::async_runtime::spawn_blocking(move || {
            let git = app.state::<catalog::Catalog>().git().map_err(
                |_| "Git is missing or too old. Install or update Git for Windows, then try again.",
            )?;
            let path = match git.clone_repository(&remote, Path::new(&parent), &name, || {
                let _ = progress.send(CloneProgress::Finishing);
            }) {
                Ok(path) => path,
                Err(error) => {
                    return Ok(CloneOutcome::Failed {
                        problem: error.problem,
                        path: error.path.as_deref().map(catalog::shown_path),
                        remaining: error.remaining.as_deref().map(catalog::shown_path),
                        downloaded: error.downloaded,
                    });
                }
            };
            match catalog::register_clone(&app, &git, &path) {
                Ok((root, repository)) => {
                    live::refresh_plan(&app);
                    Ok(CloneOutcome::Complete { root, repository })
                }
                Err(_) => Ok(CloneOutcome::Unlisted {
                    path: catalog::shown_path(&path),
                }),
            }
        })
        .await
        .map_err(|_| {
            "The clone was interrupted. Check the destination folder before retrying.".to_owned()
        })?
    }
    #[cfg(not(windows))]
    {
        let _ = (app, remote, parent, name, progress);
        Err("Cloning in the app is currently available on Windows.".into())
    }
}
