//! Open jobs: looking for them, and what a place is.

mod asker;
mod catalog;
mod fit;
mod opening;
mod places;
mod plan;
mod progress;
mod search;
#[cfg(test)]
mod tests;
mod ways;
mod words;

use contract::{ApiError, JobDetail, ListingId, ResumeFacts, Visitor};
use matching::Matcher;
use store::text::plain_text;

pub use asker::VISITORS;
pub(crate) use catalog::Underway;
pub use catalog::job_now;
pub(crate) use opening::keep_one_ready;
pub use places::{
    Found, Where, ZIP_COUNTRIES, countries_in, country_name, country_of_code, find_place, home_country, is_state_code,
    place_to_look_in, state_code,
};
pub use search::{look_for_jobs, search_jobs};
pub use ways::{look_elsewhere, ways_out};
pub use words::LOGOS;

use crate::counts::{Counted, note};
use crate::people::Person;
use crate::{Error, Result, Server, resumes};
use asker::Asker;
use catalog::{Needs, job_for};
use fit::{Listed, is_gone};

pub async fn read_job(server: &Server, person: &Person, listing: &ListingId) -> Result<JobDetail> {
    let asker = Asker::from(person);
    let (open, facts) = tokio::join!(open_job(server, &asker, listing), resumes::facts_for(server, person));
    let JobDetail { job, description, .. } = compared(open?, facts);
    let (jobs, tailored_resume) = tokio::try_join!(
        search::with_theirs(server, person, vec![job]),
        resumes::tailored_state_for(server, person, listing),
    )?;
    let [job] = jobs.try_into().expect("each job that goes in comes back");
    Ok(JobDetail {
        job,
        description,
        tailored_resume,
    })
}

/// The same for someone without an account.
pub async fn look_at_job(
    server: &Server,
    listing: &ListingId,
    facts: Option<ResumeFacts>,
    visitor: &Visitor,
) -> Result<JobDetail> {
    let open = open_job(server, &Asker::from(visitor), listing).await?;
    note(server, Counted::JobOpened);
    Ok(compared(open, facts.and_then(resumes::fitting)))
}

/// A job as anyone reads it, and what it asks for.
struct Open {
    listed: Listed,
    needs: Needs,
    description: Option<String>,
}

async fn open_job(server: &Server, asker: &Asker, listing: &ListingId) -> Result<Open> {
    let found = job_for(server, asker, listing).await.map_err(|error| match error {
        Error::Service(error) if is_gone(&error) => {
            ApiError::new(404, "job_not_found", "This job is not open any more.").into()
        }
        other => other,
    })?;
    let description = found.description.as_deref().map(plain_text);
    Ok(Open {
        needs: Needs::of(&found),
        // Read alone, a job has all that it has in a list, and more.
        listed: Listed::of(server, serde_json::from_value(serde_json::to_value(&found)?)?),
        description: description.filter(|text| !text.is_empty()),
    })
}

fn compared(open: Open, facts: Option<ResumeFacts>) -> JobDetail {
    let Open {
        mut listed,
        needs,
        description,
    } = open;
    if let Some(facts) = facts {
        listed.compare(&Matcher::new(&facts), Some(&needs));
    }
    JobDetail {
        job: listed.job,
        description,
        tailored_resume: None,
    }
}
