//! How often people without an account do a few things on a day, to see whether jobs without one are of use. It is a
//! number and nothing else: no name, no network, no job.

use contract::{FromAJob, Visitor};
use store::later::later;
use store::limits::{Limit, wait_for};

use crate::{Result, Server};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Counted {
    JobOpened,
    ResumeRead,
    Page(FromAJob),
}

impl Counted {
    fn name(self) -> &'static str {
        match self {
            Self::JobOpened => "job_opened",
            Self::ResumeRead => "resume_read",
            Self::Page(how_far) => how_far.as_str(),
        }
    }
}

/// Nobody waits for it.
pub(crate) fn note(server: &Server, what: Counted) {
    let db = server.db.clone();
    later(&*server.later, "not_counted", async move {
        sqlx::query(
            "INSERT INTO daily_counts AS so_far (what) VALUES ($1)
             ON CONFLICT (day, what) DO UPDATE SET count = so_far.count + 1",
        )
        .bind(what.name())
        .execute(&db)
        .await
        .map(drop)
    });
}

/// What a page says happened. Someone who says it all day is not counted all day, and does not hear of it.
pub(crate) async fn noted(server: &Server, how_far: FromAJob, visitor: &Visitor) -> Result<()> {
    if wait_for(&server.db, Limit::Noted, &visitor.ip).await? == 0 {
        note(server, Counted::Page(how_far));
    }
    Ok(())
}
