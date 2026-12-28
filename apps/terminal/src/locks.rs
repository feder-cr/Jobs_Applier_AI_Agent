//! A lock between the runs of AIHawk on this computer: what one must do alone, the others wait for or leave. It is the
//! system's lock on a file, not the file, so a run that is killed never leaves it behind. The version in Python takes the
//! same one.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum NotLocked {
    #[error("another run of AIHawk has the lock")]
    Busy,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Held for as long as this is.
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

/// Waits up to `patience` for another run to let go of it.
pub fn lock(path: &Path, patience: Duration) -> Result<Lock, NotLocked> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut open = OpenOptions::new();
    open.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let file = open.open(path)?;
    let until = Instant::now() + patience;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Lock { _file: file }),
            Err(TryLockError::WouldBlock) if Instant::now() < until => sleep(Duration::from_millis(50)),
            Err(TryLockError::WouldBlock) => return Err(NotLocked::Busy),
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn one_run_has_it_and_the_next_waits_or_leaves() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("data/link.lock");
        let held = lock(&path, Duration::ZERO).unwrap();
        let since = Instant::now();
        assert!(matches!(lock(&path, Duration::from_millis(200)), Err(NotLocked::Busy)));
        assert!(since.elapsed() >= Duration::from_millis(200), "it waited");
        thread::scope(|on| {
            let next = on.spawn(|| lock(&path, Duration::from_secs(20)));
            sleep(Duration::from_millis(100));
            drop(held);
            assert!(next.join().unwrap().is_ok());
        });
        assert!(lock(&path, Duration::ZERO).is_ok(), "nobody has it any more");
    }

    #[test]
    fn a_folder_that_cannot_be_made_is_not_another_run() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("file");
        std::fs::write(&file, "").unwrap();
        assert!(matches!(
            lock(&file.join("link.lock"), Duration::ZERO),
            Err(NotLocked::Io(_))
        ));
    }
}
