use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Component, Path};

use notify::event::{CreateKind, ModifyKind, RemoveKind};
use notify::{Event, EventKind};

use super::{CheckoutChange, Invalidation, ReconcileReason, RepositoryChange, WatchPlan};

pub(super) fn route(plan: &WatchPlan, event: &Event) -> BTreeSet<Invalidation> {
    let mut changes = BTreeSet::new();
    // Rename events may carry both endpoints. A relevant old path invalidates
    // even when the new path is ignored, and vice versa.
    for path in &event.paths {
        if !path.is_absolute() || path.components().any(|part| part == Component::ParentDir) {
            changes.insert(Invalidation::Reconcile(ReconcileReason::BackendRescan));
            continue;
        }
        route_path(plan, event.kind, path, &mut changes);
    }
    changes
}

fn route_path(
    plan: &WatchPlan,
    kind: EventKind,
    path: &Path,
    changes: &mut BTreeSet<Invalidation>,
) {
    // Ancestors come deepest first, so a nested checkout claims its own files.
    let mut in_checkout = false;
    let mut in_git_dir = false;
    for ancestor in path.ancestors() {
        let relative = path.strip_prefix(ancestor).expect("path ancestor");
        if let Some(owners) = plan.submodules.get(ancestor)
            && (equal(relative.as_os_str(), ".git")
                || (!plan.checkouts.contains_key(ancestor)
                    && kind_changes_name(kind)
                    && relative
                        .parent()
                        .is_some_and(|parent| equal(parent.as_os_str(), ".git"))
                    && relative
                        .file_name()
                        .is_some_and(|name| one_of(name, &["HEAD", "config"]))))
        {
            changes.extend(
                owners
                    .iter()
                    .map(|owner| Invalidation::Checkout(owner.clone(), CheckoutChange::Layout)),
            );
        }
        if let Some(checkouts) = plan.git_dirs.get(ancestor) {
            in_git_dir = true;
            if let Some(change) = checkout_metadata(relative, kind) {
                changes.extend(
                    checkouts
                        .iter()
                        .map(|path| Invalidation::Checkout(path.clone(), change)),
                );
            }
        }
        if plan.common_dirs.contains(ancestor) {
            in_git_dir = true;
            if let Some(change) = shared_metadata(relative, kind) {
                changes.insert(Invalidation::Repository(ancestor.to_owned(), change));
            }
        }
        if let Some(checkout) = plan.checkouts.get(ancestor) {
            let nested = std::mem::replace(&mut in_checkout, true);
            if equal(relative.as_os_str(), ".git") {
                // A main checkout has an administrative directory at this path.
                // Directory writes can also generate metadata-only notifications.
                if kind_changes_name(kind) || checkout.git_dir != path {
                    changes.insert(Invalidation::Checkout(
                        ancestor.to_owned(),
                        CheckoutChange::Layout,
                    ));
                }
            } else if relative.as_os_str().is_empty() || equal(relative.as_os_str(), ".gitmodules")
            {
                changes.insert(Invalidation::Checkout(
                    ancestor.to_owned(),
                    CheckoutChange::Layout,
                ));
            } else if !in_git_dir && !nested && !built_in_checkout_exclusion(relative) {
                if relative
                    .file_name()
                    .is_some_and(|name| equal(name, ".gitignore"))
                {
                    changes.insert(Invalidation::Checkout(
                        ancestor.to_owned(),
                        CheckoutChange::IgnoreRules,
                    ));
                } else if !plan
                    .ignore
                    .as_ref()
                    .is_some_and(|filter| filter.ignored(ancestor, relative))
                    // A folder is also reported when an entry in it changed.
                    // That entry has its own event.
                    && (kind_changes_name(kind) || !path.is_dir())
                {
                    if let Some(filter) = &plan.ignore {
                        filter.changed(ancestor, relative);
                    }
                    changes.insert(Invalidation::Checkout(
                        ancestor.to_owned(),
                        CheckoutChange::Worktree,
                    ));
                }
            }
        }
        if plan.roots.contains(ancestor)
            && !in_checkout
            && !in_git_dir
            && discovery_candidate(plan, path, relative, kind)
        {
            changes.insert(Invalidation::Discovery(ancestor.to_owned()));
        }
    }
}

fn checkout_metadata(path: &Path, kind: EventKind) -> Option<CheckoutChange> {
    let mut components = path.iter();
    let Some(first) = components.next() else {
        return Some(CheckoutChange::Layout);
    };
    if equal(first, "refs")
        && components.next().is_some_and(is_local_ref_namespace)
        && !is_lock(path)
    {
        return Some(CheckoutChange::LocalRefs);
    }
    if one_of(first, &["rebase-apply", "rebase-merge", "sequencer"]) {
        return Some(CheckoutChange::Operation);
    }
    if components.next().is_some() {
        return None;
    }
    if equal(first, "HEAD") {
        Some(CheckoutChange::Head)
    } else if equal(first, "index") {
        Some(CheckoutChange::Index)
    } else if equal(first, "index.lock") && kind_changes_name(kind) {
        Some(CheckoutChange::Operation)
    } else if equal(first, "config.worktree") {
        Some(CheckoutChange::IgnoreRules)
    } else if one_of(
        first,
        &[
            "MERGE_HEAD",
            "MERGE_MSG",
            "MERGE_MODE",
            "AUTO_MERGE",
            "REBASE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "BISECT_START",
            "BISECT_LOG",
        ],
    ) {
        Some(CheckoutChange::Operation)
    } else {
        None
    }
}

fn shared_metadata(path: &Path, kind: EventKind) -> Option<RepositoryChange> {
    let mut components = path.iter();
    let first = components.next()?;
    let second = components.next();
    if equal(first, "refs") {
        return (!is_lock(path) && !second.is_some_and(is_local_ref_namespace))
            .then_some(RepositoryChange::Refs);
    }
    if equal(first, "reftable")
        || (second.is_none() && one_of(first, &["packed-refs", "shallow", "FETCH_HEAD"]))
    {
        return (!is_lock(path)).then_some(RepositoryChange::Refs);
    }
    if equal(first, "worktrees") {
        let marker = components.next();
        let membership = marker.is_none() && kind_changes_name(kind);
        let configuration = marker
            .is_some_and(|name| one_of(name, &["gitdir", "commondir", "locked"]))
            && components.next().is_none();
        return (membership || configuration).then_some(RepositoryChange::Worktrees);
    }
    if equal(first, "config") && second.is_none() {
        return Some(RepositoryChange::Config);
    }
    if equal(first, "info")
        && second.is_some_and(|name| equal(name, "exclude"))
        && components.next().is_none()
    {
        return Some(RepositoryChange::IgnoreRules);
    }
    None
}

fn is_local_ref_namespace(name: &OsStr) -> bool {
    one_of(name, &["bisect", "rewritten", "worktree"])
}

fn is_lock(path: &Path) -> bool {
    path.extension().is_some_and(|ext| equal(ext, "lock"))
}

fn built_in_checkout_exclusion(relative: &Path) -> bool {
    let mut parts = relative.iter();
    parts.next().is_some_and(|first| {
        one_of(first, &[".git", ".t3-worktrees"])
            || (equal(first, ".claude")
                && parts
                    .next()
                    .is_some_and(|second| equal(second, "worktrees")))
    })
}

fn kind_changes_name(kind: EventKind) -> bool {
    matches!(
        kind,
        EventKind::Any
            | EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(ModifyKind::Name(_))
    )
}

fn discovery_candidate(plan: &WatchPlan, path: &Path, relative: &Path, kind: EventKind) -> bool {
    if !kind_changes_name(kind) {
        return false;
    }
    if let Some(marker) = relative.file_name()
        && matches!(
            kind,
            EventKind::Create(CreateKind::File) | EventKind::Remove(RemoveKind::File)
        )
        && !equal(marker, ".git")
        && !relative
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|parent| equal(parent, ".git") && one_of(marker, &["HEAD", "config"]))
    {
        return false;
    }
    let mut parts = relative.iter().peekable();
    while let Some(part) = parts.next() {
        // HEAD and config may arrive after the first scan sees a new .git directory.
        if one_of(
            part,
            &[
                "node_modules",
                "target",
                ".venv",
                "build",
                "dist",
                "Library",
                ".t3-worktrees",
            ],
        ) || (equal(part, ".claude")
            && parts.peek().is_some_and(|next| equal(next, "worktrees")))
        {
            return false;
        }
        if equal(part, ".git") {
            return parts
                .next()
                .is_none_or(|name| one_of(name, &["HEAD", "config"]) && parts.next().is_none());
        }
    }
    // Any other folder matters only when it came or went with a repository in
    // it: known checkouts for a folder that is gone, contents for a new one.
    // A bare repository is recognized by its HEAD.
    relative.as_os_str().is_empty()
        || plan.holds_checkout(path)
        || relative.file_name().is_some_and(|name| equal(name, "HEAD"))
        || std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_some())
}

fn one_of(name: &OsStr, choices: &[&str]) -> bool {
    choices.iter().any(|choice| equal(name, choice))
}

fn equal(name: &OsStr, expected: &str) -> bool {
    #[cfg(windows)]
    return name
        .as_encoded_bytes()
        .eq_ignore_ascii_case(expected.as_bytes());
    #[cfg(not(windows))]
    return name == expected;
}
