//! Keeps ignored files out of the change stream. Kernel events arrive for every
//! write, so a dev server or a build would otherwise look like an agent that is
//! still editing.
//!
//! The batching worker only looks verdicts up and records paths it does not
//! know. The consumer then asks Git about those once, in one batch, before the
//! change is reported. A build that keeps writing costs Git nothing after that.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::PathFilter;
use crate::git::{Git, GitError};

/// Paths asked about in one batch. More than this counts as a real change.
const MAX_PENDING: usize = 512;
const MAX_VERDICTS: usize = 4096;
/// The user's global ignore file is not watched, so verdicts expire.
const EXPIRES: Duration = Duration::from_secs(10 * 60);

/// Folders that tools fill with thousands of files. Git is asked about the
/// folder instead of every file in it, and still decides.
const GENERATED: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "bin",
    "obj",
    "coverage",
    "vendor",
    "venv",
    ".venv",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".cache",
    ".gradle",
    ".godot",
    ".vite",
    ".parcel-cache",
    "DerivedData",
];

#[derive(Default)]
pub struct IgnoreFilter {
    checkouts: Mutex<HashMap<PathBuf, Known>>,
}

struct Known {
    since: Instant,
    /// Ignored folders without a tracked file: everything below is ignored.
    folders: HashSet<PathBuf>,
    /// Whether one path is ignored.
    verdicts: HashMap<PathBuf, bool>,
    pending: BTreeSet<PathBuf>,
    /// A path that is known to matter changed, or too many did.
    changed: bool,
}

impl Default for Known {
    fn default() -> Self {
        Self {
            since: Instant::now(),
            folders: HashSet::new(),
            verdicts: HashMap::new(),
            pending: BTreeSet::new(),
            changed: false,
        }
    }
}

impl PathFilter for IgnoreFilter {
    fn ignored(&self, checkout: &Path, relative: &Path) -> bool {
        let mut checkouts = self.checkouts.lock().unwrap();
        let Some(known) = checkouts.get_mut(checkout) else {
            return false;
        };
        if known.since.elapsed() > EXPIRES {
            known.forget();
            return false;
        }
        known.verdicts.get(relative) == Some(&true)
            || relative
                .ancestors()
                .any(|folder| known.folders.contains(folder))
    }

    fn changed(&self, checkout: &Path, relative: &Path) {
        let mut checkouts = self.checkouts.lock().unwrap();
        let known = checkouts.entry(checkout.to_owned()).or_default();
        let path = generated_folder(relative)
            .filter(|folder| known.verdicts.get(*folder) != Some(&false))
            .unwrap_or(relative);
        if known.verdicts.get(path) == Some(&false) {
            known.changed = true;
        } else if known.pending.len() < MAX_PENDING {
            known.pending.insert(path.to_owned());
        } else {
            known.changed = true;
        }
    }
}

impl Known {
    fn forget(&mut self) {
        self.since = Instant::now();
        self.folders.clear();
        self.verdicts.clear();
    }
}

impl IgnoreFilter {
    /// The ignore rules or the tracked files of a checkout changed.
    pub fn forget(&self, checkout: &Path) {
        if let Some(known) = self.checkouts.lock().unwrap().get_mut(checkout) {
            known.forget();
        }
    }

    pub fn forget_all(&self) {
        for known in self.checkouts.lock().unwrap().values_mut() {
            known.forget();
        }
    }

    /// Whether files that Git does not ignore changed since the last call.
    /// Asks Git only about paths it has not seen. When Git can't answer, the
    /// change counts.
    pub fn settle(&self, checkout: &Path, git: Option<&Git>) -> bool {
        let (pending, changed) = {
            let mut checkouts = self.checkouts.lock().unwrap();
            let Some(known) = checkouts.get_mut(checkout) else {
                return false;
            };
            (
                std::mem::take(&mut known.pending),
                std::mem::take(&mut known.changed),
            )
        };
        if pending.is_empty() {
            return changed;
        }
        let Some(git) = git else { return true };
        let Ok(answer) = ask(git, checkout, &pending) else {
            return true;
        };
        let mut checkouts = self.checkouts.lock().unwrap();
        let known = checkouts.entry(checkout.to_owned()).or_default();
        if known.verdicts.len() + known.folders.len() > MAX_VERDICTS {
            known.forget();
        }
        let matters = answer.verdicts.values().any(|ignored| !ignored);
        known.folders.extend(answer.folders);
        known.verdicts.extend(answer.verdicts);
        changed || matters
    }
}

struct Answer {
    folders: HashSet<PathBuf>,
    verdicts: HashMap<PathBuf, bool>,
}

fn ask(git: &Git, checkout: &Path, paths: &BTreeSet<PathBuf>) -> Result<Answer, GitError> {
    let mut answer = Answer {
        folders: HashSet::new(),
        verdicts: HashMap::new(),
    };
    let is_folder =
        |path: &Path| generated_folder(path) == Some(path) && !checkout.join(path).is_file();
    // Ask about the parent folders too, so one answer covers their other files.
    // The slash keeps a deleted folder a folder.
    let parts = |path: &Path| {
        let end = if is_folder(path) { "/" } else { "" };
        path.ancestors()
            .filter(|part| !part.as_os_str().is_empty())
            .enumerate()
            .filter_map(|(depth, part)| {
                let slash = if depth == 0 { end } else { "/" };
                Some((part.to_owned(), git_spelling(part)? + slash))
            })
            .collect::<Vec<_>>()
    };
    let asked = paths
        .iter()
        .flat_map(|path| parts(path))
        .map(|(_, name)| name)
        .collect();
    let ignored = git.ignored_paths(checkout, &asked)?;
    let topmost = |path: &Path| {
        parts(path)
            .into_iter()
            .filter(|(_, name)| ignored.contains(name))
            .next_back()
            .map(|(part, _)| part)
    };
    let candidates: BTreeSet<PathBuf> = paths
        .iter()
        .filter_map(|path| topmost(path).filter(|top| top != path || is_folder(path)))
        .collect();
    let names = candidates
        .iter()
        .filter_map(|folder| git_spelling(folder))
        .collect();
    // A file added in spite of the rules is still work.
    let tracked = git.tracked_below(checkout, &names)?;
    answer.folders = candidates
        .into_iter()
        .filter(|folder| {
            !tracked
                .iter()
                .any(|file| Path::new(file).starts_with(folder))
        })
        .collect();
    for path in paths {
        let covered = path
            .ancestors()
            .any(|folder| answer.folders.contains(folder));
        if !covered {
            let ignored =
                !is_folder(path) && git_spelling(path).is_some_and(|name| ignored.contains(&name));
            answer.verdicts.insert(path.clone(), ignored);
        }
    }
    Ok(answer)
}

fn git_spelling(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    Some(if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    })
}

/// The outermost folder on the path that tools usually fill.
fn generated_folder(path: &Path) -> Option<&Path> {
    path.ancestors()
        .filter(|part| {
            part.file_name()
                .is_some_and(|name| GENERATED.iter().any(|known| name == *known))
        })
        .last()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    fn repository() -> (tempfile::TempDir, Git, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let git = Git::detect().unwrap();
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "Fixture"],
            &["config", "user.email", "fixture@example.invalid"],
        ] {
            assert!(run(&git, &root, args));
        }
        fs::write(root.join(".gitignore"), "node_modules/\nvendor/\n*.log\n").unwrap();
        (temp, git, root)
    }

    fn run(git: &Git, root: &Path, args: &[&str]) -> bool {
        Command::new(git.executable())
            .current_dir(root)
            .args(args)
            .status()
            .unwrap()
            .success()
    }

    fn write(root: &Path, path: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }

    #[test]
    fn git_decides_what_counts_and_is_asked_once() {
        let (_temp, git, root) = repository();
        let filter = IgnoreFilter::default();
        let seen = |path: &str| {
            let path = Path::new(path);
            if filter.ignored(&root, path) {
                return false;
            }
            filter.changed(&root, path);
            filter.settle(&root, Some(&git))
        };
        for path in [
            "node_modules/.vite/c",
            "logs/dev.log",
            "src/app.ts",
            "bin/tool.sh",
            "bin/tool.log",
            "vendor/kept.c",
        ] {
            write(&root, path);
        }
        assert!(run(&git, &root, &["add", "-f", "vendor/kept.c"]));

        assert!(!seen("node_modules/.vite/c"));
        assert!(!seen("logs/dev.log"));
        assert!(seen("src/app.ts"));
        // A usual build folder that Git does not ignore is work, file by file.
        assert!(seen("bin/tool.sh"));
        assert!(!seen("bin/tool.log"));
        // One tracked file keeps an ignored folder from being skipped whole.
        seen("vendor/kept.c");
        assert!(seen("vendor/kept.c"));
        assert!(!seen("vendor/generated.c"));

        // Known paths need no Git: with none to ask, an unknown one counts.
        assert!(filter.ignored(&root, Path::new("node_modules/other/deep/file.js")));
        assert!(filter.ignored(&root, Path::new("logs/dev.log")));
        filter.changed(&root, Path::new("src/app.ts"));
        assert!(filter.settle(&root, None));
        assert!(!filter.settle(&root, None));

        fs::write(root.join(".gitignore"), "").unwrap();
        filter.forget(&root);
        assert!(seen("node_modules/.vite/c"));
    }

    #[test]
    fn deleted_ignored_files_stay_ignored() {
        let (_temp, git, root) = repository();
        let filter = IgnoreFilter::default();
        filter.changed(&root, Path::new("node_modules/gone/index.js"));
        filter.changed(&root, Path::new("old.log"));
        assert!(!filter.settle(&root, Some(&git)));
        filter.changed(&root, Path::new("removed.ts"));
        assert!(filter.settle(&root, Some(&git)));
    }
}
