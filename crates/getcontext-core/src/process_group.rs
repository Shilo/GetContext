//! Process groups on macOS and Linux: the Unix counterpart of a kill-on-close
//! job object. A child started in its own group can be stopped together with
//! every process it started, unless one of them deliberately left the group
//! (`setsid`), which Git and the AI command-line tools do not do.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

/// Start the command as the leader of a new process group.
pub(crate) fn lead(command: &mut Command) -> &mut Command {
    command.process_group(0)
}

/// Stop every process in the child's group. Neither Linux nor macOS reuses a
/// process ID while a group still goes by it, so after the leader is reaped
/// this still reaches only the processes it left behind.
pub(crate) fn stop(child: &Child) -> io::Result<()> {
    let group = libc::pid_t::try_from(child.id()).map_err(io::Error::other)?;
    // SAFETY: kill has no memory-safety preconditions. A negative ID names the
    // group this child leads.
    if unsafe { libc::kill(-group, libc::SIGKILL) } == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    // No process left in the group.
    if error.raw_os_error() == Some(libc::ESRCH) {
        Ok(())
    } else {
        Err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    #[test]
    fn stopping_the_group_ends_grandchildren_too() {
        let mut command = Command::new("/bin/sh");
        // The shell starts a long sleep in the background and prints its PID.
        command
            .args(["-c", "sleep 30 & echo $!; wait"])
            .stdout(Stdio::piped());
        let mut child = lead(&mut command).spawn().unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(child.stdout.take().unwrap()),
            &mut line,
        )
        .unwrap();
        let grandchild: libc::pid_t = line.trim().parse().unwrap();

        stop(&child).unwrap();
        child.wait().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        // SAFETY: signal 0 only checks whether the process exists.
        while unsafe { libc::kill(grandchild, 0) } == 0 {
            assert!(Instant::now() < deadline, "the background sleep survived");
            std::thread::sleep(Duration::from_millis(20));
        }
        // A second stop finds an empty group.
        stop(&child).unwrap();
    }
}
