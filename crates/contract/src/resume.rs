//! The resume builder. The document is a part of JSON Resume (jsonresume.org), so it can be taken elsewhere.

use crate::ids::ListingId;
use crate::shape::{names, shape};
use crate::time::Time;

names! {
    #[derive(Default)]
    Template { #[default] Classic = "classic", Modern = "modern", Compact = "compact", Timeline = "timeline" }
    #[derive(Default)]
    Paper { #[default] Letter = "letter", A4 = "a4" }
    #[derive(Default)]
    Language { #[default] En = "en", De = "de" }
    TailoredState { Proposed = "proposed", Approved = "approved" }
}

shape! {
    #[derive(Default)]
    Location {
        #[garde(length(chars, max = 400))]
        city: String | null,
        #[garde(length(chars, max = 400))]
        region: String | null,
        #[garde(length(chars, max = 2))]
        country_code: String | null,
    }

    #[derive(Default)]
    WebProfile {
        #[garde(length(chars, max = 400))]
        network: String,
        #[garde(length(chars, max = 400))]
        url: String,
    }

    #[derive(Default)]
    Basics {
        #[garde(length(chars, max = 400))]
        name: String,
        #[garde(length(chars, max = 400))]
        label: String | null,
        #[garde(length(chars, max = 400))]
        email: String | null,
        #[garde(length(chars, max = 400))]
        phone: String | null,
        #[garde(length(chars, max = 400))]
        url: String | null,
        #[garde(length(chars, max = 2000))]
        summary: String | null,
        #[garde(dive)]
        location: Location,
        #[garde(length(max = 6), dive)]
        profiles: Vec<WebProfile>,
    }

    #[derive(Default)]
    Work {
        #[garde(length(chars, max = 400))]
        name: String,
        #[garde(length(chars, max = 400))]
        position: String,
        #[garde(length(chars, max = 400))]
        location: String | null,
        #[garde(custom(crate::values::month))]
        #[schemars(extend("pattern" = crate::values::MONTH))]
        start_date: String | null,
        #[garde(custom(crate::values::month))]
        #[schemars(extend("pattern" = crate::values::MONTH))]
        end_date: String | null,
        #[garde(length(max = 20), inner(length(chars, max = 1000)))]
        highlights: Vec<String>,
    }

    #[derive(Default)]
    School {
        #[garde(length(chars, max = 400))]
        institution: String,
        #[garde(length(chars, max = 400))]
        study_type: String | null,
        #[garde(length(chars, max = 400))]
        area: String | null,
        #[garde(custom(crate::values::month))]
        #[schemars(extend("pattern" = crate::values::MONTH))]
        start_date: String | null,
        #[garde(custom(crate::values::month))]
        #[schemars(extend("pattern" = crate::values::MONTH))]
        end_date: String | null,
        #[garde(length(chars, max = 400))]
        score: String | null,
    }

    #[derive(Default)]
    Skill {
        #[garde(length(chars, max = 400))]
        name: String,
        #[garde(length(max = 60), inner(length(chars, max = 400)))]
        keywords: Vec<String>,
    }

    #[derive(Default)]
    Project {
        #[garde(length(chars, max = 400))]
        name: String,
        #[garde(length(chars, max = 400))]
        url: String | null,
        #[garde(custom(crate::values::month))]
        #[schemars(extend("pattern" = crate::values::MONTH))]
        date: String | null,
        #[garde(length(chars, max = 1000))]
        description: String | null,
    }

    #[derive(Default)]
    Certificate {
        #[garde(length(chars, max = 400))]
        name: String,
        #[garde(length(chars, max = 400))]
        issuer: String | null,
        #[garde(custom(crate::values::month))]
        #[schemars(extend("pattern" = crate::values::MONTH))]
        date: String | null,
    }

    #[derive(Default)]
    Spoken {
        #[garde(length(chars, max = 400))]
        language: String,
        #[garde(length(chars, max = 400))]
        fluency: String | null,
    }

    #[derive(Default)]
    ResumeDocument {
        #[garde(dive)]
        basics: Basics,
        #[garde(length(max = 30), dive)]
        work: Vec<Work>,
        #[garde(length(max = 15), dive)]
        education: Vec<School>,
        #[garde(length(max = 20), dive)]
        skills: Vec<Skill>,
        #[garde(length(max = 20), dive)]
        projects: Vec<Project>,
        #[garde(length(max = 20), dive)]
        certificates: Vec<Certificate>,
        #[garde(length(max = 20), dive)]
        languages: Vec<Spoken>,
    }

    #[derive(Default, Copy, Hash)]
    ResumeLook { template: Template, paper: Paper, language: Language }

    ResumeDraft {
        #[garde(dive)]
        document: ResumeDocument,
        look: ResumeLook,
        /// Paths of values a rule guessed from the PDF, for the person to check: "work.0.startDate".
        unsure: Vec<String>,
        updated_at: Time | null,
    }

    ResumeDraftInput {
        #[garde(dive)]
        document: ResumeDocument,
        look: ResumeLook,
        /// The guesses the person has not checked yet. Without them, the whole draft counts as checked.
        #[garde(length(max = 500), inner(inner(length(chars, max = 100))))]
        unsure?: Vec<String>,
        /// The `updated_at` of the draft this was written from, or null when there was none. When another was saved
        /// since, this one is refused with 409 `draft_changed`. Without it, whatever is saved is replaced.
        #[garde(custom(crate::values::moment))]
        replaces?: Time | null,
    }

    ResumeChange {
        /// Where in the document: "work.0.highlights.2", "basics.summary".
        path: String,
        before: String | null,
        after: String | null,
    }

    TailoredResume {
        listing_id: ListingId,
        job_title: String | null,
        company: String | null,
        state: TailoredState,
        #[garde(dive)]
        document: ResumeDocument,
        look: ResumeLook,
        changes: Vec<ResumeChange>,
        created_at: Time,
    }
}
