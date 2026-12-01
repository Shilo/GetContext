//! Process containment for trusted Git executables used by the background reader.
//! The Windows job limits ordinary child processes. Git runs with the user's
//! filesystem and network permissions.

use std::io;
use std::process::{Child, Command, Stdio};

pub(super) struct Process {
    pub(super) child: Child,
    #[cfg(windows)]
    _job: std::os::windows::io::OwnedHandle,
}

/// The returned process owns the restriction for the lifetime of the query.
pub(super) fn spawn(
    command: &mut Command,
    stdin: Stdio,
    allow_children: bool,
) -> Result<Process, (&'static str, io::Error)> {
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
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::{ChildExt, CommandExt};
    use std::ptr::null;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED, ResumeThread};

    pub(super) fn spawn(
        command: &mut Command,
        allow_children: bool,
    ) -> Result<Process, (&'static str, io::Error)> {
        let job = new_job((!allow_children).then_some(1))?;
        let child = spawn_in_job(command, &job)?;
        Ok(Process { child, _job: job })
    }

    fn new_job(active_limit: Option<u32>) -> Result<OwnedHandle, (&'static str, io::Error)> {
        // SAFETY: Null pointers request an unnamed job and a non-inheritable handle.
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        if handle.is_null() {
            return Err(("create isolation job", io::Error::last_os_error()));
        }
        // SAFETY: CreateJobObjectW returned a valid, uniquely owned handle.
        let job = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if let Some(limit) = active_limit {
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            limits.BasicLimitInformation.ActiveProcessLimit = limit;
        }
        // SAFETY: The buffer matches the requested information class and remains
        // valid for the call. The job handle remains owned by this function.
        if unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
        {
            return Err(("configure isolation job", io::Error::last_os_error()));
        }
        Ok(job)
    }

    fn spawn_in_job(
        command: &mut Command,
        job: &OwnedHandle,
    ) -> Result<Child, (&'static str, io::Error)> {
        let mut child = command
            .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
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

        fn fixture_command(action: &str, marker: &Path) -> Command {
            let mut command = Command::new(env::current_exe().unwrap());
            command
                .args(["--exact", "git::isolation::windows::tests::fixture"])
                .env("IGC_ISOLATION_FIXTURE", action)
                .env("IGC_ISOLATION_MARKER", marker);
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
        fn nests_under_an_inherited_job() {
            let temp = tempfile::tempdir().unwrap();
            let outer = new_job(None).unwrap();
            let mut command = fixture_command("nested", &temp.path().join("grandchild-ran"));
            assert!(
                spawn_in_job(&mut command, &outer)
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
            let Process {
                mut child,
                _job: job,
            } = spawn_restricted(&mut fixture_command("sleep", &marker), false).unwrap();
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
        fn unsuccessful_assignment_does_not_run_the_child() {
            let temp = tempfile::tempdir().unwrap();
            let occupied_job = new_job(Some(1)).unwrap();
            let mut occupant = spawn_in_job(
                &mut fixture_command("sleep", &temp.path().join("occupant")),
                &occupied_job,
            )
            .unwrap();
            let marker = temp.path().join("rejected-child-ran");
            let error =
                spawn_in_job(&mut fixture_command("mark", &marker), &occupied_job).unwrap_err();
            assert_eq!(error.0, "assign isolation job");
            assert!(!marker.exists());
            drop(occupied_job);
            let _ = occupant.wait().unwrap();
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
            let Ok(action) = env::var("IGC_ISOLATION_FIXTURE") else {
                return;
            };
            let marker = env::var_os("IGC_ISOLATION_MARKER").unwrap();
            let marker = Path::new(&marker);
            match action.as_str() {
                "mark" => fs::write(marker, "").unwrap(),
                "sleep" => {
                    fs::write(marker, "").unwrap();
                    thread::sleep(Duration::from_secs(30));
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
