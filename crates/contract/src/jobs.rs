//! Open jobs, and what narrows a search for them.

use crate::applications::ApplicationStatus;
use crate::ids::{ApplicationId, ListingId};
use crate::resume::TailoredState;
use crate::shape::{names, shape};
use crate::text::Typed;
use crate::time::Time;

names! {
    Workplace { Remote = "remote", Hybrid = "hybrid", Onsite = "onsite" }
    Level { Internship = "internship", Entry = "entry", Mid = "mid", Senior = "senior" }
    Employment { FullTime = "full_time", PartTime = "part_time", Contract = "contract" }
    Field {
        Software = "software",
        Data = "data",
        Product = "product",
        Design = "design",
        It = "it",
        Engineering = "engineering",
        Research = "research",
        Marketing = "marketing",
        Sales = "sales",
        Operations = "operations",
        People = "people",
        Finance = "finance",
        Consulting = "consulting",
        Legal = "legal",
        Healthcare = "healthcare",
        Education = "education",
    }
    #[derive(Default)]
    Sort { #[default] Relevance = "relevance", Newest = "newest" }
    /// How far someone without an account came who pressed "Prepare application" on a job.
    FromAJob { SignUpAsked = "sign_up_asked", SignedUp = "signed_up" }
    /// What a salary is counted in.
    #[derive(Default)]
    Currency {
        #[default] Usd = "USD",
        Eur = "EUR",
        Gbp = "GBP",
        Cad = "CAD",
        Aud = "AUD",
        Chf = "CHF",
        Inr = "INR",
        Sgd = "SGD",
    }
}

shape! {
    /// How well a job fits the person's resume, from 1 to 5, as their own AI judged it.
    Score {
        #[garde(range(min = 1, max = 5))]
        value: u8,
        #[garde(length(chars, max = 400))]
        reason: String,
    }

    /// How well a job fits a resume, from 1 to 5, by plain rules: titles, skills, years, place. No AI has read either.
    JobMatch {
        #[garde(range(min = 1, max = 5))]
        value: u8,
        /// In one sentence what speaks for it, or against it.
        #[garde(length(chars, max = 400))]
        reason: String,
        /// What the job asks for that is in the resume, in the words of the job.
        has: Vec<String>,
        /// What it asks for that is not.
        lacks: Vec<String>,
    }

    /// What a resume says that a job can be compared with. No name, no address, no way to reach whoever it is about.
    #[derive(Default)]
    ResumeFacts {
        /// What they work as, the newest first.
        #[garde(length(max = 12), inner(length(chars, max = 120)))]
        titles: Vec<String>,
        /// Skills it lists as such.
        #[garde(length(max = 100), inner(length(chars, max = 80)))]
        skills: Vec<String>,
        /// What it says of their work, to look for the skills that a job names.
        #[garde(length(chars, max = 20_000))]
        text: String,
        /// How many years they have worked.
        #[garde(range(min = 0, max = 60))]
        years: i64 | null,
        /// "Austin, TX"
        #[garde(length(chars, max = 120))]
        place: String | null,
        /// Its two letters.
        #[garde(length(chars, min = 2, max = 2))]
        country: String | null,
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
        /// Beside their resume, where there is one to compare with.
        #[garde(dive)]
        #[serde(default)]
        #[schemars(!default)]
        fit: JobMatch | null,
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
        /// Nothing was asked for, and among these are remote jobs of other countries: theirs has few, or its list cannot be
        /// made right now, or nobody knows which it is. Left out when it is not so.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        from_elsewhere: bool,
    }
}
