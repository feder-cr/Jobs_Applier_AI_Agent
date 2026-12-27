//! Resumes as pages. Someone who tries the templates one after the other gets each from memory the second time.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::Utc;
use contract::{ApiError, ResumeDocument, ResumeLook, trimmed};
use paper::Drawing;
use resume::length_of;
use store::PersonId;
use store::limits::{Limit, count_against};
use tokio::sync::OnceCell;
use tokio::time::Instant;

use super::aside;
use crate::people::Person;
use crate::{Result, Server};

const MOST_KEPT: usize = 30;
const KEPT_FOR: Duration = Duration::from_secs(5 * 60);

static KEPT: Mutex<VecDeque<Kept>> = Mutex::new(VecDeque::new());

/// Empty for as long as it is being drawn. Whoever wants the same one waits for it.
type Drawn = Arc<OnceCell<Arc<Drawing>>>;

struct Kept {
    of: Wanted,
    until: Instant,
    drawn: Drawn,
}

#[derive(Clone, PartialEq)]
struct Wanted {
    person: PersonId,
    document: ResumeDocument,
    look: ResumeLook,
}

/// Refuses what no template can print. Only a new drawing counts against what one person can have drawn in a minute.
pub(super) async fn draw(
    server: &Server,
    person: &Person,
    document: ResumeDocument,
    look: ResumeLook,
) -> Result<Arc<Drawing>> {
    let wanted = Wanted {
        person: person.id,
        document,
        look,
    };
    let drawn = kept(&mut all_kept(), &wanted);
    let new = async || {
        count_against(&server.db, Limit::Resume, person.id).await?;
        let Wanted { document, look, .. } = wanted.clone();
        Ok(Arc::new(aside(move || Drawing::new(&document, &look)).await?))
    };
    let drawing = drawn.get_or_try_init(new).await;
    if drawing.is_err() {
        // Nothing worth its place.
        all_kept().retain(|one| !Arc::ptr_eq(&one.drawn, &drawn));
    }
    drawing.cloned()
}

fn all_kept() -> MutexGuard<'static, VecDeque<Kept>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn kept(all: &mut VecDeque<Kept>, wanted: &Wanted) -> Drawn {
    let now = Instant::now();
    all.retain(|one| one.until > now);
    if let Some(one) = all.iter().find(|one| one.of == *wanted) {
        return one.drawn.clone();
    }
    if all.len() == MOST_KEPT {
        all.pop_front();
    }
    let drawn = Drawn::default();
    all.push_back(Kept {
        of: wanted.clone(),
        until: now + KEPT_FOR,
        drawn: drawn.clone(),
    });
    drawn
}

/// The drawing as a file, with today's date in it.
pub(super) async fn pdf(drawing: Arc<Drawing>) -> Vec<u8> {
    aside(move || drawing.pdf(Utc::now().date_naive())).await
}

/// The drawing as an SVG for each page.
pub(super) async fn pictures(drawing: Arc<Drawing>) -> Vec<String> {
    aside(move || drawing.pictures()).await
}

/// The resume as a PDF that goes to an employer.
pub(super) async fn pdf_to_send(
    server: &Server,
    person: &Person,
    document: &ResumeDocument,
    look: ResumeLook,
) -> Result<Vec<u8>> {
    if trimmed(&document.basics.name).is_empty() || length_of(document) < 200 {
        let words = "This resume is not ready to send. Add your name and your work or your education first.";
        return Err(ApiError::new(422, "resume_unfinished", words).into());
    }
    Ok(pdf(draw(server, person, document.clone(), look).await?).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn the_last_thirty_are_kept_and_none_of_them_for_longer_than_five_minutes() {
        let wanted = |person| Wanted {
            person: PersonId(uuid::Uuid::from_u128(person)),
            document: ResumeDocument::default(),
            look: ResumeLook::default(),
        };
        let mut all = VecDeque::new();
        let drawn: Vec<_> = (0..31).map(|person| kept(&mut all, &wanted(person))).collect();
        assert_eq!(all.len(), 30);
        assert!(Arc::ptr_eq(&kept(&mut all, &wanted(1)), &drawn[1]));
        assert!(!Arc::ptr_eq(&kept(&mut all, &wanted(0)), &drawn[0]));
        tokio::time::advance(KEPT_FOR).await;
        assert!(!Arc::ptr_eq(&kept(&mut all, &wanted(30)), &drawn[30]));
        assert_eq!(all.len(), 1);
    }
}
