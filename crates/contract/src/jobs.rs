//! Open jobs, and what narrows a search for them.

use crate::applications::ApplicationStatus;
use crate::ids::{ApplicationId, ListingId};
use crate::resume::TailoredState;
use crate::shape::{names, shape};
use crate::text::Typed;
use crate::time::Time;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

names! {
    Workplace { Remote, Hybrid, Onsite }
    Level { Internship, Entry, Mid, Senior }
    Employment { FullTime, PartTime, Contract }
    Field {
        Software,
        Data,
        Product,
        Design,
        It,
        Engineering,
        Research,
        Marketing,
        Sales,
        Operations,
        People,
        Finance,
        Consulting,
        Legal,
        Healthcare,
        Education,
    }
    Sort { Relevance, Newest }
}

/// What a salary is counted in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(description = "")]
pub enum Currency {
    #[default]
    Usd,
    Eur,
    Gbp,
    Cad,
    Aud,
    Chf,
    Inr,
    Sgd,
}

impl Currency {
    pub const ALL: [Self; 8] = [
        Self::Usd,
        Self::Eur,
        Self::Gbp,
        Self::Cad,
        Self::Aud,
        Self::Chf,
        Self::Inr,
        Self::Sgd,
    ];
}

shape! {
    /// How well a job fits the person's resume, from 1 to 5, as their own AI judged it.
    Score {
        #[garde(range(min = 1, max = 5))]
        value: u8,
        #[garde(length(chars, max = 400))]
        reason: String,
    }

    /// That the person applied to this job already.
    JobApplication { application_id: ApplicationId, status: ApplicationStatus }

    Job {
        listing_id: ListingId,
        title: String,
        company: String,
        /// Where the logo of the company is on this site, for its own pages. Null when nobody knows.
        logo: String | null,
        locations: Vec<String>,
        workplace: Workplace | null,
        employment: String | null,
        salary: String | null,
        posted_at: Time | null,
        url: String,
        application: JobApplication | null,
        #[garde(dive)]
        score: Score | null,
    }

    JobDetail {
        #[serde(flatten)]
        #[garde(dive)]
        job: Job,
        description: String | null,
        /// A resume made for this job, when there is one. An approved one goes with the application.
        tailored_resume: TailoredState | null,
    }

    /// What to look for. Without any of it, the search the person saved.
    #[derive(Default)]
    JobSearch {
        #[garde(length(max = 8), dive)]
        title?: Vec<Typed<2, 120>>,
        #[garde(length(max = 8), dive)]
        place?: Vec<Typed<2, 120>>,
        #[garde(length(max = 20), dive)]
        exclude?: Vec<Typed<1, 60>>,
        remote?: bool,
        #[garde(range(min = 1, max = 30))]
        posted_within_days?: i64,
        #[garde(length(max = 3))]
        workplace?: Vec<Workplace>,
        #[garde(length(max = 4))]
        level?: Vec<Level>,
        #[garde(length(max = 3))]
        employment?: Vec<Employment>,
        #[garde(length(max = 16))]
        field?: Vec<Field>,
        #[garde(range(min = 0, max = 100_000_000))]
        pay_from?: i64,
        pay_currency?: Currency,
        #[garde(length(max = 5), dive)]
        company?: Vec<Typed<2, 80>>,
        #[garde(length(max = 20), dive)]
        exclude_company?: Vec<Typed<2, 80>>,
        visa?: bool,
        no_clearance?: bool,
        sort?: Sort,
        #[garde(range(min = 1, max = 100))]
        limit?: i64,
        #[garde(length(chars, max = 4000))]
        cursor?: String,
    }

    JobPage {
        #[garde(dive)]
        jobs: Vec<Job>,
        next_cursor: String | null,
        unknown_places: Vec<String>,
    }
}
