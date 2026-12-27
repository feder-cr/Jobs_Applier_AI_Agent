//! Every reason the service gives for not sending an application, in words for the person whose application it is.

use contract::{ApplyRefusal, Failure};
use store::text::clean_line;

use crate::service::{self, FailureReason, ServiceError};

/// Why a job was not begun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Refusal {
    pub code: ApplyRefusal,
    pub message: &'static str,
    /// It is about the person and not the job, so the other jobs of the batch would be refused too.
    pub every_job: bool,
}

const fn refusal(code: ApplyRefusal, message: &'static str) -> Refusal {
    Refusal {
        code,
        message,
        every_job: false,
    }
}

const NOT_HERE: Refusal = refusal(
    ApplyRefusal::NotSupported,
    "AIHawk cannot apply to this job. Apply on the company's site.",
);
pub(super) const ALREADY_APPLIED: Refusal =
    refusal(ApplyRefusal::AlreadyApplied, "You have applied to this job already.");
pub(super) const JOB_CLOSED: Refusal = refusal(
    ApplyRefusal::JobClosed,
    "This job is closed. The company takes no more applications.",
);
pub(super) const NONE_LEFT: Refusal = refusal(ApplyRefusal::NoApplicationsLeft, "You have no applications left.");
pub(super) const NO_ANSWER: Refusal = refusal(
    ApplyRefusal::TryLater,
    "There was no answer for this job, so nothing was sent. Try again in a minute.",
);
/// What a refusal of AIHawk's own account is kept as, whatever it said: the person can do nothing about any of them.
const OUR_TROUBLE: &str = "aihawk_unavailable";
const NO_MAIL: &str = "Your AIHawk inbox was not ready, so nothing was sent. Try again later.";

/// The code a refusal is kept with, for [`refusal_of`].
pub(super) fn code_of(error: &ServiceError) -> Option<&str> {
    if error.is_our_trouble() {
        Some(OUR_TROUBLE)
    } else {
        error.code()
    }
}

pub(super) fn refusal_of(code: Option<&str>) -> Refusal {
    use ApplyRefusal::{NotReviewable, NotSupported, OnHold, Refused, TryLater};
    let about_the_job = |of, message| refusal(of, message);
    let about_the_person = |of, message| Refusal {
        every_job: true,
        ..refusal(of, message)
    };
    match code.unwrap_or_default() {
        "unsupported_listing" | "unsupported_job" | "unsupported_ats" | "unknown_sandbox_job" => NOT_HERE,
        "already_applied" => ALREADY_APPLIED,
        "job_closed" => JOB_CLOSED,
        "review_unsupported" => about_the_job(
            NotReviewable,
            "This company's form cannot be shown before it is sent. You can send this application without reading it.",
        ),
        "application_deleted" => about_the_job(
            Refused,
            "This application is gone and was not sent. You can apply again.",
        ),
        "application_held" => about_the_job(
            OnHold,
            "Your applications to this company are on hold for now. Try again later.",
        ),
        "invalid_job_url" => about_the_job(
            NotSupported,
            "This address does not lead to a job. Check it and try again.",
        ),
        "restricted_job" => about_the_job(
            NotSupported,
            "This job is not open to everyone, so AIHawk cannot apply to it.",
        ),
        "blocked_employer" => about_the_job(
            NotSupported,
            "This job is from an agency or a job board. Find it on the company's own site.",
        ),
        "job_board_link" => about_the_job(
            NotSupported,
            "This address is a job board's. Open the job there, press Apply, and use the address that opens.",
        ),
        "assessment_required" => about_the_job(
            NotSupported,
            "This company starts with a test that only you can take. Apply on its site.",
        ),
        "sign_in_required" => about_the_job(
            NotSupported,
            "This company only takes applications from people signed in on its site. Apply there.",
        ),
        "site_paused" | "unavailable" => about_the_job(
            TryLater,
            "This company's site takes no applications right now. Try again later.",
        ),
        "member_unavailable" => {
            about_the_person(TryLater, "Your data is still being erased. Try again in a few minutes.")
        }
        "rate_limited" => about_the_person(TryLater, "Too much at once. Try again in a minute."),
        OUR_TROUBLE => about_the_person(TryLater, "AIHawk cannot do this right now. Try again later."),
        "missing_fields" => about_the_person(
            Refused,
            "Something is missing in your details. Check your name, phone number and address.",
        ),
        "invalid_candidate" => about_the_person(
            Refused,
            "Something in your details is not right. Check your phone number, address and links.",
        ),
        "invalid_resume" => about_the_person(
            Refused,
            "Your resume could not be read. Save it as a PDF again and upload it.",
        ),
        "mailbox_not_configured" | "inbox_not_created" | "inbox_address_mismatch" => {
            about_the_person(TryLater, NO_MAIL)
        }
        _ => about_the_job(Refused, "This application was not taken, and nothing was sent."),
    }
}

/// The words for a failed application. What the service says about it is written for us and not for the person.
pub(super) fn failure_words(failure: &service::Failure) -> Failure {
    use FailureReason::*;
    let message = match failure.reason {
        JobClosed => "The company closed this job before the application was sent.",
        AlreadyApplied => "The company says you applied to this job before, so nothing new was sent.",
        OutcomeUnconfirmed => "It may have arrived. AIHawk will not send it again. Look for an email from the company.",
        MissingCandidateFields => "The company's form asks for something your details do not say.",
        AnswerRejected => "The company's site did not take one of the answers.",
        ScreenedOut | SandboxDeclined => "The company's own questions ended this application.",
        EmployerAccountRequired => {
            "This company only takes applications from people with an account on its site. Apply there."
        }
        EmployerAccountExists => "You have an account on this company's site already. Sign in and apply there.",
        EmployerVerificationFailed => "The company's site could not confirm your email. Apply there yourself.",
        EmailCodeNotReceived => "The company sends a code by email, and it did not arrive in time.",
        IdentityVerificationRequired => {
            "The company asks for proof of who you are, which only you can give. Apply on its site."
        }
        AssessmentRequired => "The company asks for a test that only you can take. Apply on its site.",
        ManualStepRequired => "The company's site has a step that only you can do. Finish there.",
        UploadRequired => "The company asks for a document besides your resume. Apply on its site.",
        ResumeUploadFailed => "The company's site did not take your resume file.",
        BotProtection => "The company's site did not let the application through. Try again later.",
        SiteUnavailable => "The company's site did not answer. Nothing was sent. Try again later.",
        ApplicationLimitReached => "You reached this site's limit of applications. Try again later.",
        UnsupportedListing => "AIHawk cannot apply on the site this job is on. Apply there yourself.",
        UnsupportedScreeningFields => {
            "The company's form asks for something only you may type, like an identity number. Apply on its site."
        }
        ReviewRejected => "You decided not to send this one.",
        ReviewExpired => "The form waited 7 days for you and was not sent.",
        AnswersExpired => "The questions waited 7 days for you, and the application was not sent.",
        ApplicationHeld => "Your applications to this company are on hold for now. Try again later.",
        Cancelled => "This application was cancelled before it was sent.",
        JobBoardAccountChanged => "Something changed before this application could start. Try again.",
        MailboxNotConfigured => NO_MAIL,
        ApplicationQueueUnavailable => "This application could not start in time. Try again.",
        _ => "The company's site did not take this application and did not say why.",
    };
    // A new application makes sense once the person did what these say, whatever the service thinks of repeating.
    let again = matches!(
        failure.reason,
        MissingCandidateFields | AnswerRejected | ResumeUploadFailed | ReviewRejected | MailboxNotConfigured
    );
    let asked = failure.fields.iter().flatten().take(5);
    let asked = asked.map(|field| clean_line(field)).collect::<Vec<_>>().join(", ");
    Failure {
        reason: failure.reason.as_str().to_owned(),
        message: if asked.is_empty() {
            message.to_owned()
        } else {
            format!("{message} It is about: {asked}.")
        },
        can_retry: again || failure.retryable,
    }
}
