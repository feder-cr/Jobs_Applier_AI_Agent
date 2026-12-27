//! Applying, following an application, and reading the filled-in form before it is sent.

use crate::account::ApplicationsLeft;
use crate::ids::{ApplicationId, FieldId, ListingId, QuestionId, RequestId, ReviewId};
use crate::shape::{names, only_from_an_object, shape};
use crate::time::Time;
use crate::values::{FieldValue, JobUrl, No, Words, Yes};
use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

names! {
    ApplicationStatus {
        Sending = "sending",
        NeedsReview = "needs_review",
        NeedsAnswers = "needs_answers",
        Sent = "sent",
        NotConfirmed = "not_confirmed",
        Failed = "failed",
    }
    QuestionKind { Text = "text", Choice = "choice", Choices = "choices", YesNo = "yes_no", Date = "date" }
    /// Why a job was not started.
    ApplyRefusal {
        NoApplicationsLeft = "no_applications_left",
        AlreadyApplied = "already_applied",
        JobClosed = "job_closed",
        NotSupported = "not_supported",
        NotReviewable = "not_reviewable",
        OnHold = "on_hold",
        TryLater = "try_later",
        Refused = "refused",
    }
}

shape! {
    Failure { reason: String, message: String, can_retry: bool }

    Application {
        application_id: ApplicationId,
        status: ApplicationStatus,
        listing_id: ListingId | null,
        title: String | null,
        company: String | null,
        url: String | null,
        created_at: Time,
        updated_at: Time,
        sent_at: Time | null,
        confirmed: bool | null,
        failure: Failure | null,
        /// Whether it used one of the person's applications. Null until that is known.
        charged: bool | null,
        /// Questions still open, in the review or outside it.
        question_count: i64,
        /// Whether the person reads the filled form before it is sent.
        review: bool,
        review_expires_at: Time | null,
    }

    /// One of the answers to choose from. `value` is what is sent, `label` what the person reads.
    Choice { label: String, value: String }

    Question {
        question_id: QuestionId,
        label: String,
        kind: QuestionKind,
        choices: Vec<Choice> | null,
        context: String | null,
    }

    /// An answer that was sent along.
    GivenAnswer { label: String, value: String }

    ApplicationDetail {
        #[serde(flatten)]
        application: Application,
        questions: Vec<Question>,
        answers: Vec<GivenAnswer>,
    }

    Counts { waiting: i64, sending: i64, sent: i64, failed: i64 }

    ApplicationPage { applications: Vec<Application>, next_cursor: String | null, counts: Counts }

    #[derive(Default)]
    ApplicationList {
        status?: ApplicationStatus,
        #[garde(range(min = 1, max = 100))]
        limit?: i64,
        #[garde(length(chars, max = 400))]
        cursor?: String,
    }

    WebLink { label: String, url: String }

    /// An answer proposed by the person's own AI. Never sent unless they keep it.
    AnswerDraft { value: FieldValue, basis: String }

    /// One line of the employer's form as it stands filled in. The words are the employer's: show them as text.
    ReviewField {
        field_id: FieldId,
        section: String | null,
        label: String,
        /// text, textarea, single_select, radio, multi_select, checkbox, boolean, date, phone, email, url, file,
        /// cover_letter, typeahead, display. Treat any other like text.
        kind: String,
        value: FieldValue | null,
        /// The value in words, when the value is a code.
        shown: String | null,
        options: Vec<Choice> | null,
        required: bool,
        editable: bool,
        needs_answer: bool,
        file_name: String | null,
        /// An upload that may be left out of the application.
        removable: bool,
        links: Vec<WebLink>,
        draft: AnswerDraft | null,
    }

    /// What the person changed in one line. Null empties it.
    Edit {
        #[garde(length(chars, min = 1, max = 640))]
        field_id: FieldId,
        #[garde(custom(crate::values::edited))]
        value: FieldValue | null,
    }

    /// What goes along without a line of its own in the form.
    SentWithIt {
        name: String,
        email: String,
        phone: String,
        place: String,
        resume_file_name: String,
        tailored: bool,
    }

    Review {
        application: Application,
        /// Names exactly this version of the form. An approval must carry the one the person read.
        review_id: ReviewId,
        fields: Vec<ReviewField>,
        sent_with_it: SentWithIt,
        /// Edits the person made earlier and has not sent.
        #[garde(dive)]
        edits: Vec<Edit>,
        expires_at: Time,
    }

    /// The version of the form the person read, with what they changed in it.
    ReviewDraftInput {
        #[garde(length(chars, min = 1, max = 128))]
        review_id: ReviewId,
        #[garde(length(max = 200), dive)]
        edits: Vec<Edit>,
    }

    ReviewRejectInput {
        #[garde(length(chars, min = 1, max = 128))]
        review_id: ReviewId,
    }

    ApplyInput {
        #[garde(custom(crate::values::uuid))]
        #[schemars(extend("format" = "uuid"))]
        request_id: RequestId,
        /// True, the default: fill in the form, then wait for the person to read and approve it.
        review?: bool,
        #[garde(length(min = 1, max = crate::MAX_JOBS_PER_APPLY), dive)]
        jobs: Vec<WhichJob>,
    }

    ApplyResult { results: Vec<Applied>, applications_left: ApplicationsLeft }

    AnswersInput {
        #[garde(length(min = 1, max = 200), dive)]
        answers: Vec<Answer>,
    }

    /// The person's answer to one question: "Yes" or "No" for one that asks only that, and a date as 2026-12-24.
    Answer {
        #[garde(length(chars, min = 1, max = 400))]
        question_id: QuestionId,
        #[garde(custom(crate::values::answered))]
        value: Words,
    }
}

/// A job to apply to: one from the lists here, or one somebody found elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Validate, JsonSchema)]
#[serde(remote = "Self", untagged, rename_all_fields = "camelCase")]
#[schemars(inline, description = "")]
pub enum WhichJob {
    Listing {
        #[garde(length(chars, min = 1, max = 128))]
        listing_id: ListingId,
    },
    Address {
        #[garde(custom(crate::values::address))]
        job_url: JobUrl,
    },
}
only_from_an_object!(WhichJob);

/// What became of one job of an [`ApplyInput`]. `ok` in the JSON says which of the two it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(remote = "Self", untagged, rename_all_fields = "camelCase")]
#[schemars(inline, description = "")]
pub enum Applied {
    Started {
        ok: Yes,
        #[serde(deserialize_with = "crate::shape::or_null")]
        listing_id: Option<ListingId>,
        #[serde(deserialize_with = "crate::shape::or_null")]
        job_url: Option<String>,
        application: Box<Application>,
    },
    NotStarted {
        ok: No,
        #[serde(deserialize_with = "crate::shape::or_null")]
        listing_id: Option<ListingId>,
        #[serde(deserialize_with = "crate::shape::or_null")]
        job_url: Option<String>,
        code: ApplyRefusal,
        message: String,
        /// The one there is already, when the person applied before.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "crate::shape::given"
        )]
        #[schemars(description = "", transform = crate::shape::never_null)]
        application: Option<Box<Application>>,
    },
}
only_from_an_object!(Applied);
