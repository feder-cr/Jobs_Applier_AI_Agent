//! Open jobs: looking for them, and what a place is.
#![expect(unused_variables, reason = "what is `todo!()` is still to be written")]

mod places;

use contract::{JobDetail, JobPage, JobSearch, ListingId};
use store::PersonId;

pub use places::{Found, Where, ZIP_COUNTRIES, countries_in, country_name, country_of_code, find_place, is_state_code};

use crate::people::Person;
use crate::service::CatalogJobDetail;
use crate::{Result, Server};

pub async fn search_jobs(server: &Server, person: &Person, search: JobSearch) -> Result<JobPage> {
    todo!()
}

pub async fn read_job(server: &Server, person: &Person, listing: &ListingId) -> Result<JobDetail> {
    todo!()
}

/// The job as the service has it, or had it a few minutes ago.
pub async fn job_now(server: &Server, person: PersonId, listing: &ListingId) -> Result<CatalogJobDetail> {
    todo!()
}
