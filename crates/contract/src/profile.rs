//! Who the person is, what they look for, and the resume they brought.

use crate::account::Ready;
use crate::jobs::{Currency, Employment, Field, Level, Workplace};
use crate::shape::shape;
use crate::text::Typed;
use crate::time::Time;

shape! {
    WorkAuthorization {
        #[garde(length(chars, equal = 2))]
        country: String,
        authorized: bool,
        needs_sponsorship: bool,
    }

    Details {
        first_name: String,
        last_name: String,
        email: String,
        phone: String,
        country: String,
        postal_code: String,
        /// With the number. Some companies' forms cannot go without it. A server from before there was one says nothing of it.
        #[serde(default)]
        #[schemars(!default)]
        street: String | null,
        city: String | null,
        state: String | null,
        linkedin: String | null,
        github: String | null,
        website: String | null,
        #[garde(dive)]
        work_authorizations: Vec<WorkAuthorization>,
    }

    /// Only what is there changes.
    #[derive(Default)]
    DetailsPatch {
        first_name?: String,
        last_name?: String,
        email?: String,
        phone?: String,
        country?: String,
        postal_code?: String,
        street?: String | null,
        city?: String | null,
        state?: String | null,
        linkedin?: String | null,
        github?: String | null,
        website?: String | null,
        #[garde(dive)]
        work_authorizations?: Vec<WorkAuthorization>,
    }

    /// The search the person saved. An empty list, 0 and false ask for nothing.
    Search {
        titles: Vec<String>,
        places: Vec<String>,
        /// Remote jobs too, beside those in the places.
        remote: bool,
        exclude: Vec<String>,
        posted_within_days: i64,
        /// With "remote" and a place, remote jobs count from anywhere in the country of that place.
        #[garde(length(max = 3))]
        workplace: Vec<Workplace>,
        #[garde(length(max = 4))]
        level: Vec<Level>,
        #[garde(length(max = 3))]
        employment: Vec<Employment>,
        #[garde(length(max = 16))]
        field: Vec<Field>,
        /// A year, in `pay_currency`. Only jobs that say what they pay are found then.
        #[garde(range(min = 0, max = 100_000_000))]
        pay_from: i64,
        pay_currency: Currency,
        #[garde(length(max = 5), dive)]
        company: Vec<Typed<2, 80>>,
        #[garde(length(max = 20), dive)]
        exclude_company: Vec<Typed<2, 80>>,
        /// Employers that sponsored a visa in the United States before, without the jobs that say they do not.
        visa: bool,
        /// Without the jobs that ask for a security clearance or for US citizenship.
        no_clearance: bool,
    }

    /// Only what is there changes.
    #[derive(Default)]
    SearchPatch {
        titles?: Vec<String>,
        places?: Vec<String>,
        remote?: bool,
        exclude?: Vec<String>,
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
    }

    /// The PDF the person uploaded.
    ResumeFile { file_name: String, bytes: i64, uploaded_at: Time }

    /// Where companies write to: an address of AIHawk's, made with their first application. Null until then.
    Mail { address: String | null }

    Profile {
        #[garde(dive)]
        details: Details,
        resume: ResumeFile | null,
        #[garde(dive)]
        search: Search,
        mail: Mail,
        ready: Ready,
    }

    #[derive(Default)]
    ProfilePatch {
        #[garde(dive)]
        details?: DetailsPatch,
        #[garde(dive)]
        search?: SearchPatch,
    }

    /// What the uploaded resume says about the person, for the fields that are still empty.
    #[derive(Default)]
    Suggestions {
        first_name?: String,
        last_name?: String,
        email?: String,
        phone?: String,
        linkedin?: String,
        github?: String,
        website?: String,
        titles?: Vec<String>,
    }

    ResumeUploaded { resume: ResumeFile, suggestions: Suggestions }
}
