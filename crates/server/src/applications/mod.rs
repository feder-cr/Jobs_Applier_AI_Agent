//! Applying for a person, following what became of it, and the review they read before anything is sent.
#![expect(unused_variables, reason = "what is `todo!()` is still to be written")]

use std::collections::HashMap;

use contract::{
    AnswersInput, Application, ApplicationDetail, ApplicationId, ApplicationList, ApplicationPage, ApplyInput,
    ApplyResult, JobApplication, ListingId, Review, ReviewDraftInput, ReviewId,
};
use store::PersonId;
use tokio::time::Instant;

use crate::people::Person;
use crate::{Result, Server};

pub async fn apply(server: &Server, person: &Person, input: ApplyInput) -> Result<ApplyResult> {
    todo!()
}

pub async fn answer(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
    input: AnswersInput,
) -> Result<Application> {
    todo!()
}

pub async fn list_applications(server: &Server, person: &Person, list: ApplicationList) -> Result<ApplicationPage> {
    todo!()
}

pub async fn read_application(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
) -> Result<ApplicationDetail> {
    todo!()
}

/// The application that stands for each of these jobs. One that failed is no reason not to try again.
pub async fn applications_for(
    server: &Server,
    person: &Person,
    listings: &[ListingId],
) -> Result<HashMap<ListingId, JobApplication>> {
    todo!()
}

pub async fn read_review(server: &Server, person: &Person, application: &ApplicationId) -> Result<Review> {
    todo!()
}

pub async fn save_draft(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
    draft: ReviewDraftInput,
) -> Result<()> {
    todo!()
}

/// Sends it. Only the person's own yes to exactly this version of the form gets here.
pub async fn approve(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
    review: ReviewDraftInput,
) -> Result<Application> {
    todo!()
}

pub async fn reject(
    server: &Server,
    person: &Person,
    application: &ApplicationId,
    review: &ReviewId,
) -> Result<Application> {
    todo!()
}

/// Reads what is due, of one person or of everyone, until nothing is or the time is up. Returns how many it read.
pub async fn refresh_due(server: &Server, person: Option<PersonId>, until: Instant) -> Result<usize> {
    todo!()
}
