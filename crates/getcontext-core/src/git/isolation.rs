//! Process containment for trusted Git executables. Git runs with the user's
//! filesystem and network permissions.

use std::io;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock, RwLockReadGuard};

static STARTED: AtomicU64 = AtomicU64::new(0);

/// Held by everything that is starting a process, until its job ends it
/// together with the app. An app that quits before that leaves the process
/// behind, suspended for good and with its folder in use.
static STARTING: RwLock<()> = RwLock::new(());

pub(crate) fn starting() -> RwLockReadGuard<'static, ()> {
    STARTING.read().unwrap_or_else(PoisonError::into_inner)
}

/// For an app that quits: waits until no process is half started, and lets no
/// other start. A thread that still tries waits until the app is gone.
pub fn stop_starting_processes() {
    std::mem::forget(STARTING.write().unwrap_or_else(PoisonError::into_inner));
}

/// Git processes started since launch, for diagnostics and idle checks.
pub fn started_processes() -> u64 {
    STARTED.load(Ordering::Relaxed)
}

pub(super) struct Process {
    pub(super) child: Child,
    #[cfg(windows)]
    job: std::os::windows::io::OwnedHandle,
}

impl Process {
    /// Stop any remaining processes before the caller releases its write guard.
    pub(super) fn finish(self) -> io::Result<()> {
        #[cfg(windows)]
        {
            windows::finish(self)
        }
        #[cfg(not(windows))]
        {
            let mut child = self.child;
            if child.try_wait()?.is_none() {
                child.kill()?;
                child.wait()?;
            }
            Ok(())
        }
    }

    /// Let the process finish even if the app quits before it does. Ending Git
    /// while it changes files would leave them half updated and locked.
    pub(super) fn outlive_app(&self) -> io::Result<()> {
        #[cfg(windows)]
        windows::release(&self.job)?;
        Ok(())
    }

    /// Reap a process that ended on its own, and leave alone what it started.
    pub(super) fn release(self) -> io::Result<()> {
        self.outlive_app()?;
        let mut child = self.child;
        child.wait().map(|_| ())
    }
}

/// The returned process owns the restriction for the lifetime of the query.
/// With `allow_children`, a command the user asked for may start helpers and
/// hooks.
///
/// No console window ever opens. On Windows the process gets a console without
/// a window, and hooks, SSH and signing tools inherit it instead of opening
/// their own. This hides consoles only: a helper with a graphical window, such
/// as Git Credential Manager's sign-in, still shows it.
pub(super) fn spawn(
    command: &mut Command,
    stdin: Stdio,
    allow_children: bool,
) -> Result<Process, (&'static str, io::Error)> {
    STARTED.fetch_add(1, Ordering::Relaxed);
    let _starting = starting();
    command
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        windows::spawn(command, allow_children)
    }
    #[cfg(not(windows))]
    {
        // Development fallback. The runner can terminate only the direct child.
        let _ = allow_children;
        let child = command.spawn().map_err(|error| ("spawn", error))?;
        Ok(Process { child })
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::mem::offset_of;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::{ChildExt, CommandExt};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, ERROR_MORE_DATA, WAIT_OBJECT_0};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, IsProcessInJob,
        JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectBasicProcessIdList, JobObjectExtendedLimitInformation, QueryInformationJobObject,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, INFINITE, OpenProcess,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, ResumeThread, WaitForSingleObject,
    };

    pub(super) fn spawn(
        command: &mut Command,
        allow_children: bool,
    ) -> Result<Process, (&'static str, io::Error)> {
        let job = new_job((!allow_children).then_some(1))?;
        let child = spawn_in_job(command, &job, CREATE_NO_WINDOW)?;
        Ok(Process { child, job })
    }

    pub(super) fn finish(Process { mut child, job }: Process) -> io::Result<()> {
        let stopped = stop_tree(&job);
        // Kill-on-close also covers errors during shutdown.
        drop(job);
        let reaped = child.wait();
        stopped.and(reaped.map(|_| ()))
    }

    /// Closing the job then no longer ends its members.
    pub(super) fn release(job: &OwnedHandle) -> io::Result<()> {
        apply_limits(job, &JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default())
    }

    fn stop_tree(job: &OwnedHandle) -> io::Result<()> {
        // Prevent new children from joining between the snapshot and termination.
        let members = set_limits(job, Some(0)).and_then(|()| member_handles(job));
        if members.as_ref().is_ok_and(Vec::is_empty) {
            return Ok(());
        }
        // SAFETY: The handle identifies our private, live job.
        if unsafe { TerminateJobObject(job.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // TerminateJobObject can return before process handles signal exit.
        for process in members? {
            // SAFETY: The handle remains valid for this wait.
            if unsafe { WaitForSingleObject(process.as_raw_handle(), INFINITE) } != WAIT_OBJECT_0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }

    fn member_handles(job: &OwnedHandle) -> io::Result<Vec<OwnedHandle>> {
        // Windows returns a fixed header followed by a variable-length usize array.
        const HEADER_WORDS: usize =
            offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList) / size_of::<usize>();
        let mut buffer = vec![0usize; HEADER_WORDS + 8];
        let ids = loop {
            let bytes = u32::try_from(size_of_val(buffer.as_slice())).map_err(io::Error::other)?;
            // SAFETY: The buffer is aligned for the header and the PID array.
            if unsafe {
                QueryInformationJobObject(
                    job.as_raw_handle(),
                    JobObjectBasicProcessIdList,
                    buffer.as_mut_ptr().cast(),
                    bytes,
                    null_mut(),
                )
            } != 0
            {
                // SAFETY: A successful query filled the header in the buffer.
                let header = unsafe { &*buffer.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() };
                break &buffer[HEADER_WORDS..][..header.NumberOfProcessIdsInList as usize];
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_MORE_DATA as i32) {
                return Err(error);
            }
            buffer.resize(buffer.len() * 2, 0);
        };

        let mut members = Vec::with_capacity(ids.len());
        for &pid in ids {
            // SAFETY: OpenProcess looks up the ID and returns an owned handle.
            let handle = unsafe {
                OpenProcess(
                    PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                    0,
                    pid as u32,
                )
            };
            if handle.is_null() {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                    continue; // The process already exited.
                }
                return Err(error);
            }
            // SAFETY: The process handle is uniquely owned. Both handles stay live
            // for the membership check, which guards against PID reuse.
            let process = unsafe { OwnedHandle::from_raw_handle(handle) };
            let mut in_job = 0;
            if unsafe { IsProcessInJob(process.as_raw_handle(), job.as_raw_handle(), &mut in_job) }
                == 0
            {
                return Err(io::Error::last_os_error());
            }
            if in_job != 0 {
                members.push(process);
            }
        }
        Ok(members)
    }

    fn new_job(active_limit: Option<u32>) -> Result<OwnedHandle, (&'static str, io::Error)> {
        // SAFETY: Null pointers request an unnamed job and a non-inheritable handle.
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        if handle.is_null() {
            return Err(("create isolation job", io::Error::last_os_error()));
        }
        // SAFETY: CreateJobObjectW returned a valid, uniquely owned handle.
        let job = unsafe { OwnedHandle::from_raw_handle(handle) };
        set_limits(&job, active_limit).map_err(|error| ("configure isolation job", error))?;
        Ok(job)
    }

    fn set_limits(job: &OwnedHandle, active_limit: Option<u32>) -> io::Result<()> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if let Some(limit) = active_limit {
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            limits.BasicLimitInformation.ActiveProcessLimit = limit;
        }
        apply_limits(job, &limits)
    }

    fn apply_limits(
        job: &OwnedHandle,
        limits: &JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    ) -> io::Result<()> {
        // SAFETY: The buffer matches the requested information class and remains
        // valid for the call. The job handle remains owned by this function.
        if unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn spawn_in_job(
        command: &mut Command,
        job: &OwnedHandle,
        flags: u32,
    ) -> Result<Child, (&'static str, io::Error)> {
        let mut child = command
            .creation_flags(flags | CREATE_SUSPENDED)
            .spawn()
            .map_err(|error| ("spawn", error))?;
        // SAFETY: Both handles are live for the call. The Git thread remains
        // suspended until the kernel accepts the assignment, including nesting
        // under an inherited job if applicable.
        let result =
            if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0
            {
                Err(("assign isolation job", io::Error::last_os_error()))
            } else {
                // SAFETY: This handle belongs to the suspended primary thread of
                // the process just added to the job.
                match unsafe { ResumeThread(child.main_thread_handle().as_raw_handle()) } {
                    1 => Ok(()),
                    u32::MAX => Err(("resume isolated process", io::Error::last_os_error())),
                    _ => Err((
                        "resume isolated process",
                        io::Error::other("unexpected primary thread suspend count"),
                    )),
                }
            };
        if let Err(error) = result {
            if child.kill().is_ok() {
                let _ = child.wait();
            }
            return Err(error);
        }
        Ok(child)
    }

    #[cfg(test)]
    mod tests {
        fn spawn_restricted(
            command: &mut Command,
            pipe_stdin: bool,
        ) -> Result<Process, (&'static str, io::Error)> {
            let stdin = if pipe_stdin {
                Stdio::piped()
            } else {
                Stdio::null()
            };
            super::super::spawn(command, stdin, false)
        }
        use super::*;
        use crate::git::{Git, background_command};
        use std::env;
        use std::fs;
        use std::path::Path;
        use std::thread;
        use std::time::{Duration, Instant};

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetConsoleWindow() -> *mut std::ffi::c_void;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn IsWindowVisible(window: *mut std::ffi::c_void) -> i32;
        }

        fn fixture_command(action: &str, marker: &Path) -> Command {
            let mut command = Command::new(env::current_exe().unwrap());
            command
                .args(["--exact", "git::isolation::windows::tests::fixture"])
                .env("GETCONTEXT_ISOLATION_FIXTURE", action)
                .env("GETCONTEXT_ISOLATION_MARKER", marker);
            command
        }

        #[test]
        fn allows_local_metadata_reads_from_real_git() {
            let git = Git::detect().unwrap();
            let temp = tempfile::tempdir().unwrap();
            let mut init = background_command(git.executable(), temp.path());
            init.args(["init", "--initial-branch=main"]);
            init.env("GIT_CONFIG_NOSYSTEM", "1");
            init.env(
                "GIT_CONFIG_GLOBAL",
                temp.path().join("absent-global-config"),
            );
            let output = init.output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );

            for (args, expected_output) in [
                (&["rev-parse", "--is-inside-work-tree"][..], &b"true"[..]),
                (&["worktree", "list", "--porcelain"][..], &b"worktree "[..]),
            ] {
                let mut command = background_command(git.executable(), temp.path());
                command.args(args);
                let process = spawn_restricted(&mut command, false).unwrap();
                let output = process.child.wait_with_output().unwrap();
                assert!(
                    output.status.success(),
                    "{args:?}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                assert!(output.stdout.starts_with(expected_output));
            }
        }

        #[test]
        fn blocks_a_grandchild_that_can_normally_run() {
            let temp = tempfile::tempdir().unwrap();
            let marker = temp.path().join("grandchild-ran");
            let mut child = fixture_command("allow", &marker);
            assert!(child.status().unwrap().success());
            assert!(marker.is_file());
            fs::remove_file(&marker).unwrap();

            let process = spawn_restricted(&mut fixture_command("deny", &marker), false).unwrap();
            let output = process.child.wait_with_output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stdout)
            );
            assert!(!marker.exists());
        }

        #[test]
        fn a_command_and_its_helpers_have_no_console_window() {
            let temp = tempfile::tempdir().unwrap();
            let marker = temp.path().join("helper-checked");
            let mut command = fixture_command("console", &marker);
            let process = super::super::spawn(&mut command, Stdio::null(), true).unwrap();
            let output = process.child.wait_with_output().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stdout)
            );
            assert!(marker.is_file());
        }

        #[test]
        fn nests_under_an_inherited_job() {
            let temp = tempfile::tempdir().unwrap();
            let outer = new_job(None).unwrap();
            let mut command = fixture_command("nested", &temp.path().join("grandchild-ran"));
            assert!(
                spawn_in_job(&mut command, &outer, CREATE_NO_WINDOW)
                    .unwrap()
                    .wait()
                    .unwrap()
                    .success()
            );
        }

        #[test]
        fn job_close_cancels_a_running_child() {
            let temp = tempfile::tempdir().unwrap();
            let marker = temp.path().join("child-started");
            let Process { mut child, job } =
                spawn_restricted(&mut fixture_command("sleep", &marker), false).unwrap();
            let started = Instant::now();
            while !marker.is_file() && started.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(5));
            }
            assert!(marker.is_file());
            assert!(child.try_wait().unwrap().is_none());
            drop(job);
            child.wait().unwrap();
            assert!(started.elapsed() < Duration::from_secs(10));
        }

        #[test]
        fn a_released_child_survives_the_job() {
            let temp = tempfile::tempdir().unwrap();
            let mut command = fixture_command("sleep", &temp.path().join("started"));
            let process = super::super::spawn(&mut command, Stdio::null(), true).unwrap();
            process.outlive_app().unwrap();
            let Process { mut child, job } = process;
            drop(job);
            thread::sleep(Duration::from_millis(200));
            assert!(child.try_wait().unwrap().is_none());
            child.kill().unwrap();
            child.wait().unwrap();
        }

        #[test]
        fn quitting_leaves_no_half_started_process() {
            let marker = tempfile::tempdir().unwrap().path().join("unused");
            for _ in 0..5 {
                // Whatever the fixture starts belongs to this job from its first moment.
                let everything = new_job(None).unwrap();
                let mut quitting = spawn_in_job(
                    &mut fixture_command("quit", &marker),
                    &everything,
                    CREATE_NO_WINDOW,
                )
                .unwrap();
                assert!(quitting.wait().unwrap().success());
                let quit = Instant::now();
                let mut left = member_handles(&everything).unwrap().len();
                while left > 0 && quit.elapsed() < Duration::from_secs(2) {
                    thread::sleep(Duration::from_millis(10));
                    left = member_handles(&everything).unwrap().len();
                }
                assert_eq!(left, 0, "processes outlived the app that started them");
            }
        }

        #[test]
        fn unsuccessful_assignment_does_not_run_the_child() {
            let temp = tempfile::tempdir().unwrap();
            let occupied_job = new_job(Some(1)).unwrap();
            let mut occupant = spawn_in_job(
                &mut fixture_command("sleep", &temp.path().join("occupant")),
                &occupied_job,
                CREATE_NO_WINDOW,
            )
            .unwrap();
            let marker = temp.path().join("rejected-child-ran");
            let error = spawn_in_job(
                &mut fixture_command("mark", &marker),
                &occupied_job,
                CREATE_NO_WINDOW,
            )
            .unwrap_err();
            assert_eq!(error.0, "assign isolation job");
            assert!(!marker.exists());
            drop(occupied_job);
            let _ = occupant.wait().unwrap();
        }

        #[test]
        fn shutdown_limit_prevents_new_job_members() {
            let temp = tempfile::tempdir().unwrap();
            let job = new_job(None).unwrap();
            set_limits(&job, Some(0)).unwrap();
            let marker = temp.path().join("rejected-child-ran");
            let error = spawn_in_job(
                &mut fixture_command("mark", &marker),
                &job,
                CREATE_NO_WINDOW,
            )
            .unwrap_err();
            assert_eq!(error.0, "assign isolation job");
            assert!(!marker.exists());
        }

        #[test]
        fn reports_missing_executable_as_spawn_error() {
            let temp = tempfile::tempdir().unwrap();
            let mut command = Command::new(temp.path().join("missing.exe"));
            let Err((stage, error)) = spawn_restricted(&mut command, false) else {
                panic!("spawn succeeded for an absent executable");
            };
            assert_eq!(stage, "spawn");
            assert_eq!(error.kind(), io::ErrorKind::NotFound);
        }

        #[test]
        fn fixture() {
            let Ok(action) = env::var("GETCONTEXT_ISOLATION_FIXTURE") else {
                return;
            };
            let marker = env::var_os("GETCONTEXT_ISOLATION_MARKER").unwrap();
            let marker = Path::new(&marker);
            match action.as_str() {
                "console" | "helper-console" => {
                    // SAFETY: Plain queries of this process's own console.
                    let window = unsafe { GetConsoleWindow() };
                    assert!(window.is_null() || unsafe { IsWindowVisible(window) } == 0);
                    if action == "console" {
                        let mut helper = fixture_command("helper-console", marker);
                        assert!(helper.status().unwrap().success());
                    } else {
                        fs::write(marker, "").unwrap();
                    }
                }
                "mark" => fs::write(marker, "").unwrap(),
                "sleep" => {
                    fs::write(marker, "").unwrap();
                    thread::sleep(Duration::from_secs(30));
                }
                "quit" => {
                    let git = Git::detect().unwrap();
                    for _ in 0..8 {
                        let mut command = background_command(git.executable(), Path::new("."));
                        command.arg("--version");
                        thread::spawn(move || {
                            while let Ok(process) = spawn_restricted(&mut command, false) {
                                let _ = process.finish();
                            }
                        });
                    }
                    thread::sleep(Duration::from_millis(300));
                    crate::git::stop_starting_processes();
                    std::process::exit(0);
                }
                "allow" => assert!(fixture_command("mark", marker).status().unwrap().success()),
                "deny" => assert!(fixture_command("mark", marker).status().is_err()),
                "nested" => {
                    let process =
                        spawn_restricted(&mut fixture_command("deny", marker), false).unwrap();
                    let output = process.child.wait_with_output().unwrap();
                    assert!(
                        output.status.success(),
                        "{}",
                        String::from_utf8_lossy(&output.stdout)
                    );
                }
                _ => panic!("unexpected fixture action {action}"),
            }
        }
    }
}
