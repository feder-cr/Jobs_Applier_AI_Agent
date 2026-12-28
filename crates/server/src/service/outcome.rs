//! What a call that did not work says about what it asked for.

use std::time::Duration;

use contract::{ApiError, Extra};
use store::log::{Facts, Failure, facts};

/// How a call to the service failed. Its message stays out, because that can quote what was sent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ServiceError {
    #[error("the service refused: {} {}", .0.status, .0.code.as_deref().unwrap_or("without a code"))]
    Refused(Refusal),
    #[error("the service did not answer")]
    NoAnswer,
    #[error("the service answered something else")]
    Unreadable,
    /// It never left this server.
    #[error("the service cannot be asked this")]
    NotAsked,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub code: Option<String>,
    pub missing_fields: Vec<String>,
    pub retry_after: Option<Duration>,
    pub request_id: Option<String>,
}

/// What became of a change that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It was not made, and asking again is the same.
    Refused,
    /// It was not made, and may be soon.
    Later,
    /// It may have been made.
    Unknown,
}

impl From<tsenta::Error> for ServiceError {
    fn from(error: tsenta::Error) -> Self {
        match error {
            tsenta::Error::Api(error) => Self::Refused(Refusal {
                status: error.status().as_u16(),
                code: error.code().map(str::to_owned),
                missing_fields: error.missing_fields().to_vec(),
                retry_after: error.retry_after(),
                request_id: error.request_id().map(str::to_owned),
            }),
            tsenta::Error::Connection(_) => Self::NoAnswer,
            tsenta::Error::Decode(_) => Self::Unreadable,
            _ => Self::NotAsked,
        }
    }
}

impl ServiceError {
    pub fn outcome(&self) -> Outcome {
        match self {
            Self::NotAsked => Outcome::Later,
            Self::NoAnswer | Self::Unreadable => Outcome::Unknown,
            Self::Refused(Refusal { status: 429 | 503, .. }) => Outcome::Later,
            Self::Refused(_) if self.is_our_trouble() => Outcome::Later,
            Self::Refused(Refusal { status: 400..500, .. }) => Outcome::Refused,
            Self::Refused(_) => Outcome::Unknown,
        }
    }

    /// AIHawk's own account was refused: a key that does not work, or no credit left. Nothing the person did or can
    /// change.
    pub fn is_our_trouble(&self) -> bool {
        self.code() == Some("jobs_quota_exceeded") || matches!(self.status(), Some(401..=403))
    }

    pub fn status(&self) -> Option<u16> {
        if let Self::Refused(refusal) = self {
            Some(refusal.status)
        } else {
            None
        }
    }

    pub fn code(&self) -> Option<&str> {
        if let Self::Refused(refusal) = self {
            refusal.code.as_deref()
        } else {
            None
        }
    }

    /// How long to wait before the same call is made again, or None when it must not be. `safe` is a call that changes
    /// nothing the second time.
    pub(super) fn wait_before_another_try(&self, safe: bool) -> Option<Duration> {
        /// A longer wait is not asked of anyone who looks at a page.
        const LONGEST: Duration = Duration::from_millis(1500);
        const USUAL: Duration = Duration::from_millis(500);
        /// Whoever asks for more than this is not asked again a second later.
        const TOO_LONG: Duration = Duration::from_secs(60);
        match self {
            Self::NoAnswer => safe.then_some(USUAL),
            Self::Refused(refusal) => {
                let again = match refusal.status {
                    429 => matches!(refusal.code.as_deref(), None | Some("rate_limited")),
                    // It says so only before it has done anything.
                    503 => true,
                    500 | 502 | 504 => safe,
                    _ => false,
                };
                let wait = refusal.retry_after.unwrap_or(USUAL);
                (again && wait <= TOO_LONG).then(|| wait.min(LONGEST))
            }
            Self::Unreadable | Self::NotAsked => None,
        }
    }

    /// What to tell the person when whoever called had no words of their own.
    pub fn words(&self) -> ApiError {
        let unavailable = |words| ApiError::new(503, "unavailable", words);
        match self {
            _ if self.is_our_trouble() => unavailable("AIHawk cannot do this right now. Try again later."),
            Self::Refused(Refusal {
                status: 429,
                retry_after,
                ..
            }) => {
                let wait = retry_after.unwrap_or(Duration::from_secs(30)).as_secs_f64().ceil();
                ApiError::new(429, "rate_limited", "Too much at once. Try again in a minute.").with(Extra {
                    retry_after_seconds: Some(wait as i64),
                    ..Extra::default()
                })
            }
            _ => unavailable("AIHawk cannot do this right now. Try again in a minute."),
        }
    }
}

impl Failure for ServiceError {
    fn facts(&self) -> Facts {
        let kind = match self {
            Self::Refused(_) => "service_refused",
            Self::NoAnswer => "service_did_not_answer",
            Self::Unreadable => "service_answer_unreadable",
            Self::NotAsked => "service_not_asked",
        };
        let Self::Refused(refusal) = self else {
            return facts([("error", Some(kind.into()))]);
        };
        facts([
            ("error", Some(kind.into())),
            ("status", Some(refusal.status.into())),
            ("code", refusal.code.as_deref().map(Into::into)),
            ("requestId", refusal.request_id.as_deref().map(Into::into)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(status: u16, code: &str) -> ServiceError {
        ServiceError::Refused(Refusal {
            status,
            code: Some(code.into()),
            ..Refusal::default()
        })
    }

    #[test]
    fn what_got_no_clear_no_may_have_been_done() {
        use Outcome::*;
        for (error, outcome) in [
            (ServiceError::NoAnswer, Unknown),
            (ServiceError::Unreadable, Unknown),
            (refused(500, "internal"), Unknown),
            (refused(200, "no_json"), Unknown),
            (refused(503, "unavailable"), Later),
            (refused(429, "rate_limited"), Later),
            (refused(401, "invalid_api_key"), Later),
            (refused(402, "credit_required"), Later),
            (refused(409, "already_applied"), Refused),
            (refused(422, "missing_fields"), Refused),
        ] {
            assert_eq!(error.outcome(), outcome, "{error}");
        }
    }

    #[test]
    fn a_change_nobody_knows_the_end_of_is_never_asked_for_again() {
        let changes = |error: ServiceError| error.wait_before_another_try(false);
        assert_eq!(changes(ServiceError::NoAnswer), None);
        assert_eq!(changes(refused(500, "internal")), None);
        assert_eq!(changes(refused(429, "jobs_quota_exceeded")), None);
        assert!(changes(refused(503, "unavailable")).is_some());
        assert!(changes(refused(429, "rate_limited")).is_some());
        let reads = |error: ServiceError| error.wait_before_another_try(true);
        assert!(reads(ServiceError::NoAnswer).is_some());
        assert!(reads(refused(502, "bad_gateway")).is_some());
        assert_eq!(reads(ServiceError::Unreadable), None);
        assert_eq!(reads(refused(404, "job_not_found")), None);
    }

    #[test]
    fn nobody_waits_longer_than_a_page_can() {
        let after = |seconds| {
            let refusal = Refusal {
                status: 429,
                retry_after: Some(Duration::from_secs(seconds)),
                ..Refusal::default()
            };
            ServiceError::Refused(refusal).wait_before_another_try(false)
        };
        let millis = Duration::from_millis;
        assert_eq!(
            [after(0), after(1), after(60)],
            [millis(0), millis(1000), millis(1500)].map(Some)
        );
        assert_eq!(after(61), None);
        assert_eq!(ServiceError::NoAnswer.wait_before_another_try(true), Some(millis(500)));
    }

    #[test]
    fn a_person_hears_whether_waiting_helps_and_nothing_of_our_account() {
        let ours = refused(402, "credit_required").words();
        assert_eq!((ours.status, ours.code.as_str()), (503, "unavailable"));
        assert_eq!(ours.message, "AIHawk cannot do this right now. Try again later.");
        assert_eq!(refused(429, "rate_limited").words().extra.retry_after_seconds, Some(30));
        assert_eq!(
            ServiceError::NoAnswer.words().message,
            "AIHawk cannot do this right now. Try again in a minute."
        );
    }
}
