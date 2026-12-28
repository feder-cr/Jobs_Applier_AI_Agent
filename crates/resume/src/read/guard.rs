//! Opens a file a stranger made in a process of its own, with a limit on its memory and its time. A small file can unpack
//! to gigabytes, and a thread in Rust cannot be ended from outside.
//!
//! The process is this same program, started again with `--read-pdf`: its `main` calls [`child`] before anything else.

use super::{PdfText, ReadResume, read_resume, read_text};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const CHILD: &str = "--read-pdf";
const TEXT: &str = "text";
const RESUME: &str = "resume";

const LONGEST: Duration = Duration::from_secs(5);
#[cfg(target_os = "linux")]
const MOST_MEMORY: u64 = 600 * 1024 * 1024;
/// Far more than the text of twenty pages.
const MOST_ANSWERED: u64 = 20 * 1024 * 1024;

/// Why a file was given up. To the person it is a file that cannot be read; the server writes down which.
#[derive(Debug, thiserror::Error)]
pub enum GivenUp {
    #[error("it took longer than {LONGEST:?}")]
    Slow,
    #[error("its reader ended with {0}")]
    Ended(ExitStatus),
    #[error("its reader could not be started: {0}")]
    NotStarted(#[from] io::Error),
    #[error("its reader's answer was cut: {0}")]
    Cut(#[from] serde_json::Error),
}

/// The text and the links of a PDF. None when it is damaged, locked with a password, or no PDF at all. This blocks.
pub fn text_of(pdf: &[u8]) -> Result<Option<PdfText>, GivenUp> {
    ask(TEXT, pdf)
}

/// The resume in a PDF. None as above, and when it does not read as a resume. This blocks.
pub fn resume_of(pdf: &[u8]) -> Result<Option<ReadResume>, GivenUp> {
    ask(RESUME, pdf)
}

/// Whether this process was started to read a file, which is then done: `main` returns.
pub fn child() -> bool {
    // Not `args`, which ends every program whose arguments are not all text.
    let mut asked = std::env::args_os().skip(1);
    if asked.next().is_none_or(|first| first != CHILD) {
        return false;
    }
    limit();
    let mut pdf = Vec::new();
    let read = io::stdin().read_to_end(&mut pdf);
    let what = asked.next();
    let answered = match (read, what.as_deref().and_then(OsStr::to_str)) {
        (Ok(_), Some(TEXT)) => answer(&read_text(pdf)),
        (Ok(_), Some(RESUME)) => answer(&read_resume(pdf)),
        _ => false,
    };
    if !answered {
        std::process::exit(1);
    }
    true
}

fn answer(found: &impl Serialize) -> bool {
    serde_json::to_writer(io::stdout().lock(), found).is_ok()
}

/// Little memory, little time, and no file or connection but the ones it was started with.
fn limit() {
    #[cfg(unix)]
    {
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
        let most = |resource, most| {
            // Where the server itself may have less, that stays: nobody may ask for more again.
            let most = getrlimit(resource).maximum.map_or(most, |has| has.min(most));
            let limit = Rlimit {
                current: Some(most),
                maximum: Some(most),
            };
            setrlimit(resource, limit).expect("one may always ask for less");
        };
        #[cfg(target_os = "linux")]
        most(Resource::As, MOST_MEMORY);
        most(Resource::Cpu, LONGEST.as_secs());
        most(Resource::Nofile, 3);
    }
}

fn ask<Found: DeserializeOwned>(what: &str, pdf: &[u8]) -> Result<Option<Found>, GivenUp> {
    // One file at a time, so that many together cannot take what the server itself needs.
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    // On Linux the program that runs, also when a newer one has taken its place on the disk.
    #[cfg(target_os = "linux")]
    let program = "/proc/self/exe";
    #[cfg(not(target_os = "linux"))]
    let program = std::env::current_exe()?;
    let mut child = Command::new(program)
        .args([CHILD, what])
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let (into, from) = (child.stdin.take(), child.stdout.take());
    let (ended, answer) = thread::scope(|scope| {
        // Both at once: each side may wait for the other to read. One that ends early has said why by how it ended.
        scope.spawn(move || into.map(|mut into| into.write_all(pdf)));
        let answer = scope.spawn(move || {
            let mut answer = Vec::new();
            from.map(|from| from.take(MOST_ANSWERED).read_to_end(&mut answer))
                .transpose()
                .map(|_| answer)
        });
        (wait(&mut child), answer.join().unwrap_or_else(|_| Ok(Vec::new())))
    });
    let status = ended?;
    if !status.success() {
        return Err(GivenUp::Ended(status));
    }
    Ok(serde_json::from_slice(&answer?)?)
}

/// Waits for its end, and makes one when it takes too long.
fn wait(child: &mut Child) -> Result<ExitStatus, GivenUp> {
    let until = Instant::now() + LONGEST;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(2)),
            late => {
                child.kill()?;
                child.wait()?;
                return Err(late.map_or_else(GivenUp::NotStarted, |_| GivenUp::Slow));
            }
        }
    }
}
