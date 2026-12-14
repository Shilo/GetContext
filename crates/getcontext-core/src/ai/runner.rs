use super::ManualFallback::{self, *};
use super::host::{Budget, CliOutput};
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub(super) const OUTPUT_LIMIT: usize = 128 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(10);

pub(super) fn run(
    mut command: Command,
    input: &[u8],
    budget: &Budget<'_>,
    limit: usize,
) -> Result<CliOutput, ManualFallback> {
    budget.check()?;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Dropping the tree on any early return stops the CLI and everything it
    // started; no cancellation or timeout path joins blocked I/O.
    let mut tree = tree::Tree::spawn(command)?;
    let child = tree.child();

    let mut stdin = child.stdin.take().ok_or(CliFailed)?;
    let input = input.to_vec();
    let writer = thread::Builder::new()
        .spawn(move || stdin.write_all(&input))
        .map_err(|_| CliFailed)?;
    let output_size = Arc::new(AtomicUsize::new(0));
    let stdout = drain(
        child.stdout.take().ok_or(CliFailed)?,
        &output_size,
        true,
        limit,
    )?;
    let stderr = drain(
        child.stderr.take().ok_or(CliFailed)?,
        &output_size,
        true,
        limit,
    )?;
    budget.check()?;
    tree.start()?;

    let status = loop {
        check_limits(budget, &output_size, limit)?;
        if let Some(status) = tree.child().try_wait().map_err(|_| CliFailed)? {
            break status;
        }
        thread::sleep(POLL_INTERVAL);
    };
    // End any remaining descendants even on success.
    drop(tree);
    while !(writer.is_finished() && stdout.is_finished() && stderr.is_finished()) {
        check_limits(budget, &output_size, limit)?;
        thread::sleep(POLL_INTERVAL);
    }
    check_limits(budget, &output_size, limit)?;

    let input_result = writer.join().map_err(|_| CliFailed)?;
    let stdout = stdout
        .join()
        .map_err(|_| CliFailed)?
        .map_err(|_| CliFailed)?;
    let stderr = stderr
        .join()
        .map_err(|_| CliFailed)?
        .map_err(|_| CliFailed)?;
    if status.success() && input_result.is_err() {
        return Err(CliFailed);
    }
    Ok(CliOutput {
        success: status.success(),
        stdout,
        stderr,
    })
}

fn check_limits(
    budget: &Budget<'_>,
    size: &AtomicUsize,
    limit: usize,
) -> Result<(), ManualFallback> {
    budget.check()?;
    if size.load(Ordering::Relaxed) > limit {
        return Err(OutputTooLarge);
    }
    Ok(())
}

fn drain(
    mut pipe: impl Read + Send + 'static,
    output_size: &Arc<AtomicUsize>,
    keep: bool,
    limit: usize,
) -> Result<JoinHandle<io::Result<Vec<u8>>>, ManualFallback> {
    let output_size = Arc::clone(output_size);
    thread::Builder::new()
        .spawn(move || {
            let mut bytes = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let count = pipe.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                if output_size.fetch_add(count, Ordering::Relaxed) + count > limit {
                    break;
                }
                if keep {
                    bytes.extend_from_slice(&buffer[..count]);
                }
            }
            Ok(bytes)
        })
        .map_err(|_| CliFailed)
}

/// The CLI and every process it starts, stopped together when dropped.
#[cfg(windows)]
mod tree {
    use super::ManualFallback::{self, *};
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, GetProcessIdOfThread, OpenThread, ResumeThread,
        THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
    };

    /// A kill-on-close job holding the CLI, which starts suspended.
    pub(super) struct Tree {
        child: Child,
        _job: OwnedHandle,
    }

    impl Tree {
        pub fn spawn(mut command: Command) -> Result<Self, ManualFallback> {
            let job = kill_on_close_job()?;
            let mut child = command
                .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED)
                .spawn()
                .map_err(|_| CliFailed)?;
            // The initial thread is still suspended. If job assignment is
            // refused, terminate the child before it can run any code.
            if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0
            {
                let _ = child.kill();
                return Err(IsolationUnverified);
            }
            Ok(Self { child, _job: job })
        }

        pub fn child(&mut self) -> &mut Child {
            &mut self.child
        }

        /// Let the CLI run, once its pipes are drained.
        pub fn start(&self) -> Result<(), ManualFallback> {
            resume_initial_thread(&self.child)
        }
    }

    fn own_handle(raw: HANDLE) -> Result<OwnedHandle, ManualFallback> {
        if raw.is_null() || raw == INVALID_HANDLE_VALUE {
            return Err(IsolationUnverified);
        }
        // Every caller passes a newly opened handle with unique ownership.
        Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
    }

    fn kill_on_close_job() -> Result<OwnedHandle, ManualFallback> {
        let job = own_handle(unsafe { CreateJobObjectW(null(), null()) })?;
        // SAFETY: zero is the documented initialization for every unused field.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
        {
            return Err(IsolationUnverified);
        }
        Ok(job)
    }

    fn resume_initial_thread(child: &Child) -> Result<(), ManualFallback> {
        // std keeps the process handle and closes the primary thread handle.
        // A CREATE_SUSPENDED process has one thread until we resume it.
        let snapshot = own_handle(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) })?;
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut found = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) };
        while found != 0 {
            if entry.th32OwnerProcessID == child.id() {
                let thread = own_handle(unsafe {
                    OpenThread(
                        THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
                        0,
                        entry.th32ThreadID,
                    )
                })?;
                if unsafe { GetProcessIdOfThread(thread.as_raw_handle()) } == child.id()
                    && unsafe { ResumeThread(thread.as_raw_handle()) } == 1
                {
                    return Ok(());
                }
                break;
            }
            entry.dwSize = size_of::<THREADENTRY32>() as u32;
            found = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) };
        }
        Err(IsolationUnverified)
    }
}

/// The CLI leads its own process group, which is stopped when dropped.
#[cfg(unix)]
mod tree {
    use super::ManualFallback::{self, *};
    use crate::process_group;
    use std::process::{Child, Command};

    pub(super) struct Tree {
        child: Child,
    }

    impl Tree {
        pub fn spawn(mut command: Command) -> Result<Self, ManualFallback> {
            let child = process_group::lead(&mut command)
                .spawn()
                .map_err(|_| CliFailed)?;
            Ok(Self { child })
        }

        pub fn child(&mut self) -> &mut Child {
            &mut self.child
        }

        /// The CLI already runs: a Unix child can't start suspended, and its
        /// group exists from the start.
        pub fn start(&self) -> Result<(), ManualFallback> {
            Ok(())
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = process_group::stop(&self.child);
            // Reap the leader if it hasn't been yet; it was just killed.
            let _ = self.child.wait();
        }
    }
}
