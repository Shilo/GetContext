//! Runs the Git commands a user asked for: local steps without any time
//! limit, transfers with progress, a stop signal and a limit on silence.

use super::isolation;
use super::write::WriteError;
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(20);
/// How long to read on after Git exited. A daemon that a hook started can
/// keep the pipes open for as long as it runs.
const PIPE_GRACE: Duration = Duration::from_secs(1);
const STDOUT_LIMIT: usize = 16 * 1024 * 1024;
const TAIL_LIMIT: usize = 64 * 1024;
/// Long enough for a sign-in in the browser and for a server that checks a
/// large push without saying so.
const STALL_LIMIT: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncStage {
    Connecting,
    Transferring,
    /// Local work: unpacking, refs and files. It is never interrupted once
    /// refs or files change.
    Updating,
    /// The pre-push hook runs.
    Hook,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SyncProgress {
    pub stage: SyncStage,
    pub percent: Option<u8>,
}

/// How a transfer reports and how it can be stopped. A transfer has no total
/// time limit. It ends by itself only after `stall_limit` without any sign of
/// progress, and never while a hook runs or local refs and files change.
#[derive(Clone, Copy)]
pub struct Transfer<'a> {
    pub cancel: Option<&'a AtomicBool>,
    pub progress: Option<&'a dyn Fn(SyncProgress)>,
    pub stall_limit: Duration,
}

impl Default for Transfer<'_> {
    fn default() -> Self {
        Self {
            cancel: None,
            progress: None,
            stall_limit: STALL_LIMIT,
        }
    }
}

impl Transfer<'_> {
    pub(super) fn report(&self, progress: SyncProgress) {
        if let Some(report) = self.progress {
            report(progress);
        }
    }

    pub(super) fn cancelled(&self) -> bool {
        self.cancel
            .is_some_and(|cancel| cancel.load(Ordering::Acquire))
    }
}

pub(super) struct Finished {
    pub(super) status: ExitStatus,
    pub(super) stdout: Vec<u8>,
    /// The end of standard error, without progress lines. Unredacted.
    pub(super) stderr: String,
    /// The end of both streams in the order they arrived. Unredacted.
    pub(super) output: String,
    pub(super) hook_failed: bool,
}

/// Runs a local command to its end, whatever time it takes.
pub(super) fn run_local(
    command: &mut Command,
    input: Option<Vec<u8>>,
    progress: &mut dyn FnMut(SyncProgress),
) -> Result<Finished, WriteError> {
    supervise(command, input, |captured, _| {
        captured.settling = true;
        if let Some(Seen {
            stage: Some(stage),
            percent,
        }) = captured.progress.take()
        {
            progress(SyncProgress { stage, percent });
        }
        None
    })
}

/// Runs a fetch, push or clone.
pub(super) fn run_transfer(
    command: &mut Command,
    transfer: &Transfer,
    push: bool,
) -> Result<Finished, WriteError> {
    if transfer.cancelled() {
        return Err(WriteError::Cancelled { push: false });
    }
    let mut trace = Trace::attach(command).map_err(|_| WriteError::Io {
        step: "prepare the transfer",
    })?;
    let mut shown = SyncProgress {
        stage: SyncStage::Connecting,
        percent: None,
    };
    transfer.report(shown);
    let mut active = Instant::now();
    let mut seen = (0, 0);
    let mut finished = supervise(command, None, |captured, exited| {
        trace.read();
        captured.settling = trace.settling;
        let progress = captured.progress.take();
        let now = (captured.bytes, trace.offset);
        if now != seen || trace.hook.is_some() {
            seen = now;
            active = Instant::now();
        }
        let mut next = SyncProgress {
            stage: trace.stage,
            percent: None,
        };
        if next.stage == shown.stage {
            next.percent = shown.percent;
        }
        if trace.hook.is_none()
            && let Some(progress) = progress
        {
            next = SyncProgress {
                stage: progress.stage.unwrap_or(next.stage),
                percent: progress.percent,
            };
            trace.stage = next.stage;
        }
        if next != shown {
            shown = next;
            transfer.report(shown);
        }
        if exited || trace.settling {
            return None;
        }
        if transfer.cancelled() {
            return Some(WriteError::Cancelled { push });
        }
        if active.elapsed() >= transfer.stall_limit {
            return Some(WriteError::Stalled {
                push,
                minutes: transfer.stall_limit.as_secs() / 60,
            });
        }
        None
    })?;
    trace.read();
    finished.hook_failed = trace.hook_failed;
    Ok(finished)
}

/// Starts the command and watches it. `check` runs at every poll and may
/// return a reason to stop the whole process tree.
fn supervise(
    command: &mut Command,
    input: Option<Vec<u8>>,
    mut check: impl FnMut(&mut Captured, bool) -> Option<WriteError>,
) -> Result<Finished, WriteError> {
    let io_error = || WriteError::Io { step: "run Git" };
    let stdin = if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut process = isolation::spawn(command, stdin, true).map_err(|_| io_error())?;
    let captured = Arc::new(Mutex::new(Captured::default()));
    let started = (|| {
        let child = &mut process.child;
        let stdout = child.stdout.take().expect("stdout was piped");
        let stderr = child.stderr.take().expect("stderr was piped");
        let readers = [
            read_pipe(stdout, captured.clone(), true)?,
            read_pipe(stderr, captured.clone(), false)?,
        ];
        if let Some(bytes) = input {
            let mut pipe = child.stdin.take().expect("stdin was piped");
            // Git may stop reading early; its exit code tells the outcome.
            thread::Builder::new().spawn(move || pipe.write_all(&bytes))?;
        }
        io::Result::Ok(readers)
    })();
    let Ok(readers) = started else {
        let _ = process.finish();
        return Err(io_error());
    };
    let mut outlives_app = false;
    let status = loop {
        match process.child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(_) => {
                let _ = process.finish();
                return Err(io_error());
            }
        }
        let (reason, settling) = {
            let mut captured = lock(&captured);
            (check(&mut captured, false), captured.settling)
        };
        if settling && !outlives_app {
            outlives_app = process.outlive_app().is_ok();
        }
        if let Some(reason) = reason {
            process.finish().map_err(|_| io_error())?;
            return Err(reason);
        }
        thread::sleep(POLL);
    };
    let exited = Instant::now();
    while exited.elapsed() < PIPE_GRACE && !readers.iter().all(thread::JoinHandle::is_finished) {
        thread::sleep(Duration::from_millis(5));
    }
    // Git ended on its own. Like a terminal, leave what it started alone: a
    // sign-in may have opened the user's browser, a hook may have started a
    // daemon.
    process.release().map_err(|_| io_error())?;
    let mut captured = lock(&captured);
    check(&mut captured, true);
    Ok(Finished {
        status,
        stdout: std::mem::take(&mut captured.stdout),
        stderr: captured.stderr.text(),
        output: captured.all.text(),
        hook_failed: false,
    })
}

fn lock(captured: &Mutex<Captured>) -> MutexGuard<'_, Captured> {
    captured.lock().unwrap_or_else(|error| error.into_inner())
}

#[derive(Default)]
struct Captured {
    stdout: Vec<u8>,
    stderr: Tail,
    all: Tail,
    progress: Option<Seen>,
    bytes: u64,
    /// Local refs or files are changing: this must run to its end.
    settling: bool,
}

impl Captured {
    fn line(&mut self, line: &[u8], stdout: bool) {
        let text = String::from_utf8_lossy(line);
        let text = text.trim_end();
        if !stdout {
            if let Some(seen) = parse_progress(text) {
                self.progress = Some(seen);
                return;
            }
            self.stderr.push(text);
        }
        self.all.push(text);
    }
}

/// The last lines, up to a byte limit.
#[derive(Default)]
struct Tail {
    lines: VecDeque<String>,
    size: usize,
}

impl Tail {
    fn push(&mut self, line: &str) {
        self.size += line.len() + 1;
        self.lines.push_back(line.to_owned());
        while self.size > TAIL_LIMIT
            && let Some(line) = self.lines.pop_front()
        {
            self.size -= line.len() + 1;
        }
    }

    fn text(&self) -> String {
        self.lines.iter().fold(String::new(), |mut text, line| {
            text.push_str(line);
            text.push('\n');
            text
        })
    }
}

fn read_pipe(
    mut pipe: impl Read + Send + 'static,
    captured: Arc<Mutex<Captured>>,
    stdout: bool,
) -> io::Result<thread::JoinHandle<()>> {
    thread::Builder::new().spawn(move || {
        let mut buffer = [0; 16 * 1024];
        let mut pending = Vec::new();
        loop {
            let count = match pipe.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let mut captured = lock(&captured);
            captured.bytes += count as u64;
            if stdout {
                let room = STDOUT_LIMIT - captured.stdout.len();
                captured
                    .stdout
                    .extend_from_slice(&buffer[..count.min(room)]);
            }
            for byte in &buffer[..count] {
                match byte {
                    b'\n' | b'\r' => {
                        if !pending.is_empty() || *byte == b'\n' {
                            captured.line(&pending, stdout);
                            pending.clear();
                        }
                    }
                    _ if pending.len() < TAIL_LIMIT / 4 => pending.push(*byte),
                    _ => {}
                }
            }
        }
        if !pending.is_empty() {
            lock(&captured).line(&pending, stdout);
        }
    })
}

struct Seen {
    /// None for counting and compressing, which do not mark a new stage.
    stage: Option<SyncStage>,
    percent: Option<u8>,
}

fn parse_progress(line: &str) -> Option<Seen> {
    let line = line.trim_start();
    let (remote, line) = match line.strip_prefix("remote: ") {
        Some(line) => (true, line.trim_start()),
        None => (false, line),
    };
    if (line.starts_with("Total ") && line.contains("(delta"))
        || line.starts_with("Delta compression using")
    {
        return Some(Seen {
            stage: None,
            percent: None,
        });
    }
    let (label, rest) = line.split_once(": ")?;
    let stage = match label {
        "Receiving objects" | "Writing objects" => Some(SyncStage::Transferring),
        "Resolving deltas" | "Unpacking objects" | "Updating files" | "Checking out files"
        | "Filtering content" => Some(SyncStage::Updating),
        "Enumerating objects"
        | "Counting objects"
        | "Finding sources"
        | "Compressing objects"
        | "Checking connectivity" => None,
        _ => return None,
    };
    if remote || stage.is_none() {
        return Some(Seen {
            stage: None,
            percent: None,
        });
    }
    let percent = rest
        .split_once('%')
        .and_then(|(number, _)| number.trim().parse::<u8>().ok())
        .filter(|percent| *percent <= 100);
    Some(Seen { stage, percent })
}

/// Git's own event log of the running command. It says exactly when the
/// transfer ends and local refs start to change, and when the pre-push hook
/// runs and fails. Git's messages do not.
struct Trace {
    file: tempfile::NamedTempFile,
    offset: u64,
    pending: Vec<u8>,
    stage: SyncStage,
    /// Local refs or files are changing: stopping now could leave a lock.
    settling: bool,
    hook: Option<u64>,
    hook_failed: bool,
}

impl Trace {
    fn attach(command: &mut Command) -> io::Result<Self> {
        let file = tempfile::Builder::new()
            .prefix("getcontext-sync-")
            .tempfile()?;
        command.env("GIT_TRACE2_EVENT", file.path());
        command.env("GIT_TRACE2_EVENT_NESTING", "3");
        // Never the values of settings or variables, whatever is configured.
        command.env("GIT_TRACE2_CONFIG_PARAMS", "");
        command.env("GIT_TRACE2_ENV_VARS", "");
        Ok(Self {
            file,
            offset: 0,
            pending: Vec::new(),
            stage: SyncStage::Connecting,
            settling: false,
            hook: None,
            hook_failed: false,
        })
    }

    fn read(&mut self) {
        let mut bytes = Vec::new();
        let file: &mut File = self.file.as_file_mut();
        if file
            .seek(SeekFrom::Start(self.offset))
            .and_then(|_| file.read_to_end(&mut bytes))
            .is_err()
        {
            return;
        }
        self.offset += bytes.len() as u64;
        for byte in bytes {
            if byte == b'\n' {
                let line = std::mem::take(&mut self.pending);
                self.event(&line);
            } else {
                self.pending.push(byte);
            }
        }
    }

    fn event(&mut self, line: &[u8]) {
        let Ok(event) = serde_json::from_slice::<serde_json::Value>(line) else {
            return;
        };
        let text = |key: &str| event[key].as_str().unwrap_or_default();
        // Commands started by this one have a session ID with a slash.
        if text("sid").contains('/') {
            return;
        }
        match (text("event"), text("category"), text("label")) {
            ("region_leave", "fetch", "remote_refs") => self.settling = true,
            ("region_enter", "fetch", "fetch_refs") => {
                self.settling = false;
                self.stage = SyncStage::Transferring;
            }
            ("region_leave", "fetch", "fetch_refs")
            | ("region_leave", "transport_push", "push_refs")
            | ("region_enter", "unpack_trees", "unpack_trees") => {
                self.settling = true;
                self.stage = SyncStage::Updating;
            }
            ("region_enter", "transport_push", "push_refs") => {
                self.stage = SyncStage::Transferring;
            }
            ("child_start", ..) if text("hook_name") == "pre-push" => {
                self.hook = event["child_id"].as_u64();
                self.stage = SyncStage::Hook;
            }
            ("child_exit", ..)
                if self.hook.is_some() && event["child_id"].as_u64() == self.hook =>
            {
                self.hook = None;
                self.stage = SyncStage::Connecting;
                self.hook_failed |= event["code"].as_i64() != Some(0);
            }
            _ => {}
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::{Path, PathBuf};
    use std::process;
    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    const FIXTURE_ROLE: &str = "GETCONTEXT_SYNC_TREE_FIXTURE_ROLE";
    const FIXTURE_PIDS: &str = "GETCONTEXT_SYNC_TREE_FIXTURE_PIDS";

    fn fixture_child(role: &str, pids: &Path) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "git::runner::tests::process_tree_fixture"])
            .env(FIXTURE_ROLE, role)
            .env(FIXTURE_PIDS, pids);
        command
    }

    /// The two descendants, as handles when they still run.
    fn descendants(pids: &Path) -> Vec<Option<OwnedHandle>> {
        let pids = fs::read_to_string(pids).expect("both descendants started");
        assert_eq!(pids.lines().count(), 2);
        pids.lines()
            .map(|pid| {
                let access = PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
                // SAFETY: A successful OpenProcess gives this test its own handle.
                let handle = unsafe { OpenProcess(access, 0, pid.parse().unwrap()) };
                if handle.is_null() {
                    assert_eq!(
                        io::Error::last_os_error().raw_os_error(),
                        Some(ERROR_INVALID_PARAMETER as i32)
                    );
                    return None;
                }
                // SAFETY: The handle is valid and owned by this test.
                let process = unsafe { OwnedHandle::from_raw_handle(handle) };
                // SAFETY: The handle remains live for the wait.
                let ended = unsafe { WaitForSingleObject(process.as_raw_handle(), 0) };
                (ended != WAIT_OBJECT_0).then_some(process)
            })
            .collect()
    }

    #[test]
    fn stopping_ends_every_descendant() {
        let temp = tempfile::tempdir().unwrap();
        let pids = temp.path().join("descendant-pids");
        let result = run_transfer(
            &mut fixture_child("waiting-root", &pids),
            &Transfer {
                stall_limit: Duration::from_secs(5),
                ..Transfer::default()
            },
            false,
        );
        assert_eq!(
            result.err(),
            Some(WriteError::Stalled {
                push: false,
                minutes: 0
            })
        );
        assert!(descendants(&pids).iter().all(Option::is_none));
    }

    #[test]
    fn a_daemon_neither_delays_the_result_nor_is_stopped_with_git() {
        let temp = tempfile::tempdir().unwrap();
        let pids = temp.path().join("descendant-pids");
        let started = Instant::now();
        let finished = run_local(&mut fixture_child("root", &pids), None, &mut |_| {}).unwrap();
        assert!(finished.status.success());
        assert!(started.elapsed() < Duration::from_secs(10));
        while !pids.is_file() && started.elapsed() < Duration::from_secs(10) {
            thread::sleep(POLL);
        }
        thread::sleep(Duration::from_millis(100));
        let running = descendants(&pids);
        assert!(running.iter().all(Option::is_some));
        for process in running.into_iter().flatten() {
            // SAFETY: The handle is live and may terminate this fixture process.
            unsafe { TerminateProcess(process.as_raw_handle(), 0) };
        }
    }

    #[test]
    fn reads_progress_lines() {
        let read = |line| parse_progress(line).map(|seen| (seen.stage, seen.percent));
        assert_eq!(
            read("Receiving objects:  45% (9/20), 2.00 MiB | 1.00 MiB/s"),
            Some((Some(SyncStage::Transferring), Some(45)))
        );
        assert_eq!(
            read("Updating files: 100% (3/3), done."),
            Some((Some(SyncStage::Updating), Some(100)))
        );
        assert_eq!(
            read("remote: Compressing objects:  50% (1/2)"),
            Some((None, None))
        );
        assert_eq!(read("remote: error: GH006: Protected branch update"), None);
        assert_eq!(read("fatal: could not read"), None);
    }

    #[test]
    #[expect(
        clippy::zombie_processes,
        reason = "the fixture root must exit before its Windows child"
    )]
    fn process_tree_fixture() {
        let Ok(role) = std::env::var(FIXTURE_ROLE) else {
            return;
        };
        let pids = PathBuf::from(std::env::var_os(FIXTURE_PIDS).unwrap());
        match role.as_str() {
            // This direct child exits, leaving a descendant with both pipes.
            "root" => {
                let _ = fixture_child("pipe-holder", &pids).spawn().unwrap();
            }
            "waiting-root" => {
                let mut child = fixture_child("pipe-holder", &pids).spawn().unwrap();
                child.wait().unwrap();
            }
            "pipe-holder" => {
                let mut leaf = fixture_child("leaf", &pids)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap();
                fs::write(&pids, format!("{}\n{}\n", process::id(), leaf.id())).unwrap();
                leaf.wait().unwrap();
            }
            "leaf" => thread::sleep(Duration::from_secs(20)),
            _ => panic!("unknown fixture role"),
        }
    }
}
