//! Claude Code while it runs, in a group of its own, so that it is stopped whole: at the end, at a timeout and at Ctrl+C,
//! with any helper it left behind.

use std::io;
use std::process::ExitStatus;
use std::time::Duration;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::time::timeout;

/// How long it is waited for to end after its answer. One that has answered may stay.
const PARTING: Duration = Duration::from_secs(5);

/// Stopped when this goes out of scope.
pub struct Running {
    child: Child,
    #[cfg(unix)]
    group: Option<rustix::process::Pid>,
    /// Everything in it ends when it is closed.
    #[cfg(windows)]
    _group: Option<win32job::Job>,
}

impl Running {
    pub fn start(mut command: Command) -> io::Result<Self> {
        #[cfg(unix)]
        command.process_group(0);
        let child = command.kill_on_drop(true).spawn()?;
        Ok(Self {
            #[cfg(unix)]
            group: child
                .id()
                .and_then(|id| rustix::process::Pid::from_raw(id.try_into().ok()?)),
            #[cfg(windows)]
            _group: child.raw_handle().and_then(group_of),
            child,
        })
    }

    pub fn output(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    pub fn pipes(&mut self) -> Option<(ChildStdin, ChildStdout)> {
        self.child.stdin.take().zip(self.child.stdout.take())
    }

    async fn end(&mut self) -> Option<ExitStatus> {
        timeout(PARTING, self.child.wait()).await.ok()?.ok()
    }

    pub async fn is_well(&mut self) -> bool {
        self.end().await.is_some_and(|ended| ended.success())
    }

    /// Waits for its end, and says whether something on this computer killed it.
    pub async fn ended(&mut self) -> bool {
        let ended = self.end().await;
        #[cfg(unix)]
        return ended.is_some_and(|ended| std::os::unix::process::ExitStatusExt::signal(&ended).is_some());
        #[cfg(not(unix))]
        return ended.is_none();
    }
}

#[cfg(windows)]
fn group_of(child: std::os::windows::io::RawHandle) -> Option<win32job::Job> {
    let mut limits = win32job::ExtendedLimitInfo::new();
    limits.limit_kill_on_job_close();
    let job = win32job::Job::create_with_limit_info(&limits).ok()?;
    job.assign_process(child as isize).ok()?;
    Some(job)
}

#[cfg(unix)]
impl Drop for Running {
    fn drop(&mut self) {
        if let Some(group) = self.group {
            // Nobody is left in it when all ended by themselves.
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
    }
}
