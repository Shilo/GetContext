//! Which paths Git ignores, asked in one batch. The file watcher uses this to
//! tell build output and logs from work.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Instant;

use super::{DEFAULT_READ_LIMIT, Git, GitError, background_command, run_bounded};

impl Git {
    /// The given checkout-relative paths (with `/`) that Git ignores. A
    /// tracked file is never ignored, whatever the rules say.
    pub fn ignored_paths(
        &self,
        cwd: &Path,
        paths: &BTreeSet<String>,
    ) -> Result<BTreeSet<String>, GitError> {
        if paths.is_empty() {
            return Ok(BTreeSet::new());
        }
        let mut input = Vec::new();
        for path in paths {
            input.extend_from_slice(path.as_bytes());
            input.push(0);
        }
        let mut command = background_command(&self.executable, cwd);
        command.args(["check-ignore", "-z", "--stdin"]);
        let label = "check-ignore";
        let output = run_bounded(
            &mut command,
            label,
            Instant::now(),
            DEFAULT_READ_LIMIT,
            Some(input),
        )?;
        // Exit 1 means that no path is ignored.
        if output.status.code() == Some(1) && output.stdout.is_empty() {
            return Ok(BTreeSet::new());
        }
        Ok(records(&output.checked(label, cwd)?))
    }

    /// Tracked files at or below the given directories.
    pub fn tracked_below(
        &self,
        cwd: &Path,
        directories: &BTreeSet<String>,
    ) -> Result<BTreeSet<String>, GitError> {
        if directories.is_empty() {
            return Ok(BTreeSet::new());
        }
        let mut command = background_command(&self.executable, cwd);
        command
            .args(["--literal-pathspecs", "ls-files", "-z", "--"])
            .args(directories);
        let label = "ls-files";
        let output = run_bounded(
            &mut command,
            label,
            Instant::now(),
            DEFAULT_READ_LIMIT,
            None,
        )?;
        Ok(records(&output.checked(label, cwd)?))
    }
}

fn records(output: &[u8]) -> BTreeSet<String> {
    output
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect()
}
