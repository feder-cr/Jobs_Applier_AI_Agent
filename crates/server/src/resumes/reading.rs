//! Opens the files of strangers, one after the other, each in a process of its own.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use contract::ApiError;
use resume::read::guard::{self, GivenUp};
use resume::read::{PdfText, ReadResume, read_resume, read_text};
use serde_json::json;
use store::PersonId;
use store::log::{Facts, Failure, facts, log_failure};
use tokio::sync::{Semaphore, SemaphorePermit, watch};
use tokio::time::{Instant, timeout};
use uuid::Uuid;

use super::aside;
use crate::{Error, Result};

/// A file made to be slow takes five seconds, and an installed terminal waits a minute for its answer.
const PATIENCE: Duration = Duration::from_secs(45);

static LINE: LazyLock<Line> = LazyLock::new(Line::default);
/// Whether this program can be started again to read a file, because its `main` asked [`child`] first.
static HAS_READER: AtomicBool = AtomicBool::new(false);

/// Whether this process was started to read one file. Then that is done, and `main` returns at once: it calls this
/// before anything else, because each file is read by this same program, started again.
pub fn child() -> bool {
    HAS_READER.store(true, Ordering::Relaxed);
    guard::child()
}

/// What a PDF says, line by line, and the addresses behind its words. None when the file is damaged, locked with a
/// password, made to be slow, or no PDF at all.
pub async fn pdf_text(person: PersonId, pdf: Arc<Vec<u8>>) -> Result<Option<PdfText>> {
    read(person, pdf, guard::text_of, read_text).await
}

/// The same from someone who does not say whose file it is, and so does not hear either when it was not read at all.
pub async fn read_pdf(pdf: Vec<u8>) -> Option<PdfText> {
    let whose = PersonId(Uuid::new_v4());
    pdf_text(whose, Arc::new(pdf)).await.ok().flatten()
}

/// The parts of the resume in it. None as above, and when it does not read as a resume.
pub(super) async fn pdf_resume(person: PersonId, pdf: Arc<Vec<u8>>) -> Result<Option<ReadResume>> {
    read(person, pdf, guard::resume_of, read_resume).await
}

async fn read<T: Send + 'static>(
    person: PersonId,
    pdf: Arc<Vec<u8>>,
    guarded: fn(&[u8]) -> Result<Option<T>, GivenUp>,
    here: fn(Vec<u8>) -> Option<T>,
) -> Result<Option<T>> {
    let Ok(turn) = timeout(PATIENCE, LINE.turn(person)).await else {
        let words = "AIHawk has many files to read right now. Try again in a minute.";
        return Err(ApiError::new(503, "unavailable", words).into());
    };
    let (bytes, started) = (pdf.len(), Instant::now());
    let read = aside(move || {
        // With the file, so that whoever hangs up in the middle does not let the next one in.
        let _turn = turn;
        if HAS_READER.load(Ordering::Relaxed) {
            guarded(&pdf)
        } else if cfg!(any(test, feature = "testing")) {
            // The `main` of a test is not ours.
            Ok(here(pdf.to_vec()))
        } else {
            Err(GivenUp::NotStarted(std::io::ErrorKind::Unsupported.into()))
        }
    });
    or_nothing(read.await.map_err(NotRead), |stopped| {
        let milliseconds = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let more = json!({ "milliseconds": milliseconds, "bytes": bytes });
        log_failure("pdf_stopped", stopped, more);
    })
}

/// A reader that ends before it is done says that the file is no good. One that never began says nothing about it.
fn or_nothing<T>(read: Result<Option<T>, NotRead>, log: impl FnOnce(&NotRead)) -> Result<Option<T>> {
    match read {
        Ok(read) => Ok(read),
        Err(ours @ NotRead(GivenUp::NotStarted(_))) => Err(Error::broken(&ours)),
        Err(theirs) => {
            log(&theirs);
            Ok(None)
        }
    }
}

struct NotRead(GivenUp);

impl Failure for NotRead {
    fn facts(&self) -> Facts {
        let (error, cause) = match &self.0 {
            GivenUp::Slow => ("reader_too_slow", None),
            GivenUp::Ended(status) => ("reader_ended", Some(status.to_string())),
            GivenUp::NotStarted(error) => ("reader_not_started", Some(format!("{:?}", error.kind()))),
            GivenUp::Cut(_) => ("reader_said_too_much", None),
        };
        facts([("error", Some(error.into())), ("cause", cause.map(Into::into))])
    }
}

/// The line in front of the reader. Everyone has one file in it at a time, so whoever sends ten of them, each made to be
/// slow, holds up the others by one.
struct Line {
    people: watch::Sender<HashSet<PersonId>>,
    reader: Semaphore,
}

impl Default for Line {
    fn default() -> Self {
        Self {
            people: watch::Sender::default(),
            // Each reader may take 600 MB, on a server that has 2 GB.
            reader: Semaphore::new(1),
        }
    }
}

impl Line {
    async fn turn(&self, person: PersonId) -> Turn<'_> {
        let mut changes = self.people.subscribe();
        while !self.people.send_if_modified(|people| people.insert(person)) {
            changes
                .changed()
                .await
                .expect("the line is there for as long as someone stands in it");
        }
        let place = Place { line: self, person };
        let reader = self.reader.acquire().await.expect("nobody closes it");
        Turn {
            _reader: reader,
            _place: place,
        }
    }
}

struct Place<'a> {
    line: &'a Line,
    person: PersonId,
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.line.people.send_if_modified(|people| people.remove(&self.person));
    }
}

struct Turn<'a> {
    _reader: SemaphorePermit<'a>,
    _place: Place<'a>,
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;

    use futures_util::future::{join, join_all};
    use tokio::time::sleep;

    use super::*;

    const SLOW: Duration = Duration::from_secs(5);

    fn person(number: u128) -> PersonId {
        PersonId(Uuid::from_u128(number))
    }

    /// When someone's file is read, and how long that takes.
    async fn read_in(line: &Line, whose: u128, long: Duration) -> Duration {
        let start = Instant::now();
        let _turn = line.turn(person(whose)).await;
        sleep(long).await;
        start.elapsed()
    }

    #[tokio::test(start_paused = true)]
    async fn whoever_sends_ten_slow_files_holds_up_the_others_by_one() {
        let line = Line::default();
        let slow = join_all((0..10).map(|_| read_in(&line, 1, SLOW)));
        let others = join(read_in(&line, 2, Duration::ZERO), read_in(&line, 3, Duration::ZERO));
        let (mut slow, others) = join(slow, others).await;
        assert_eq!(others, (SLOW, SLOW));
        slow.sort();
        assert_eq!(slow, (1..=10).map(|at| at * SLOW).collect::<Vec<_>>());
    }

    #[tokio::test(start_paused = true)]
    async fn whoever_leaves_the_line_holds_up_nobody() {
        let line = Line::default();
        let reading = line.turn(person(1)).await;
        for _ in 0..3 {
            assert!(timeout(SLOW, line.turn(person(2))).await.is_err());
        }
        drop(reading);
        assert_eq!(read_in(&line, 2, Duration::ZERO).await, Duration::ZERO);
        assert!(line.people.borrow().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_file_whose_turn_does_not_come_is_not_called_a_bad_one() {
        let _reading = LINE.turn(person(1)).await;
        let Err(Error::Refused(refused)) = pdf_text(person(2), Arc::default()).await else {
            panic!("it was read")
        };
        assert_eq!((refused.status, refused.code.as_str()), (503, "unavailable"));
    }

    #[tokio::test]
    async fn whoever_hangs_up_keeps_the_place_until_the_file_is_read() {
        static BOTH: Barrier = Barrier::new(2);
        let begins_and_ends = |_| {
            BOTH.wait();
            BOTH.wait();
            Some(())
        };
        let person = PersonId(Uuid::new_v4());
        let reading = tokio::spawn(read(person, Arc::default(), |_| Ok(None), begins_and_ends));
        aside(|| BOTH.wait()).await;
        reading.abort();
        assert!(reading.await.unwrap_err().is_cancelled());
        let stays = LINE.people.borrow().contains(&person);
        aside(|| BOTH.wait()).await;
        assert!(stays);
        drop(LINE.turn(person).await);
    }

    #[test]
    fn only_a_reader_that_began_says_that_a_file_is_no_good() {
        let not_started = GivenUp::NotStarted(std::io::ErrorKind::NotFound.into());
        assert!(or_nothing::<()>(Err(NotRead(not_started)), |_| panic!("it was not stopped")).is_err());
        let mut logged = false;
        let read = or_nothing::<()>(Err(NotRead(GivenUp::Slow)), |_| logged = true);
        assert!(matches!(read, Ok(None)) && logged);
    }

    #[test]
    fn the_log_says_why_a_file_was_given_up_and_nothing_of_what_is_in_it() {
        let quoting = serde_json::from_str::<u8>(r#""jane.doe@example.com""#).unwrap_err();
        let kinds = [
            GivenUp::Slow,
            GivenUp::Cut(quoting),
            GivenUp::NotStarted(std::io::ErrorKind::OutOfMemory.into()),
        ];
        let facts = kinds.map(|why| json!(NotRead(why).facts()));
        assert_eq!(
            facts,
            [
                json!({ "error": "reader_too_slow" }),
                json!({ "error": "reader_said_too_much" }),
                json!({ "error": "reader_not_started", "cause": "OutOfMemory" }),
            ]
        );
    }
}
