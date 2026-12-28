//! What can go wrong for a person who asked for something, and what they hear of it.

use std::panic::Location;

use contract::{ApiError, Extra, Reply};
use serde_json::json;
use store::limits::CountError;
use store::log::{Facts, Failure, facts, log_failure};
use store::seal::OpenError;

use crate::service::ServiceError;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// In words for the person.
    #[error(transparent)]
    Refused(#[from] ApiError),
    /// The service behind us said no or nothing, and whoever called it had no words for that.
    #[error(transparent)]
    Service(#[from] ServiceError),
    /// Our own fault. What there is to know of it is for the log.
    #[error("something broke: {0:?}")]
    Broken(Facts),
}

macro_rules! broken_by {
    ($($cause:ty),* $(,)?) => { $(
        impl From<$cause> for Error {
            /// Remembers where the `?` stands, because nobody looks at it before the request is over.
            #[track_caller]
            fn from(cause: $cause) -> Self {
                Self::broken(&cause)
            }
        }
    )* };
}
broken_by!(
    sqlx::Error,
    serde_json::Error,
    OpenError,
    crate::mail::EmailError,
    crate::money::PaymentError,
);

impl From<CountError> for Error {
    #[track_caller]
    fn from(cause: CountError) -> Self {
        match cause {
            CountError::Over(refusal) => Self::Refused(refusal),
            CountError::Database(error) => error.into(),
        }
    }
}

impl Failure for Error {
    fn facts(&self) -> Facts {
        match self {
            Self::Refused(ApiError { status, code, .. }) => facts([
                ("error", Some("refused".into())),
                ("status", Some((*status).into())),
                ("code", Some(code.as_str().into())),
            ]),
            Self::Service(error) => error.facts(),
            Self::Broken(facts) => facts.clone(),
        }
    }
}

impl Error {
    #[track_caller]
    pub fn broken(cause: &impl Failure) -> Self {
        let place = Location::caller();
        let mut facts = cause.facts();
        facts.insert("where".into(), format!("{}:{}", place.file(), place.line()).into());
        Self::Broken(facts)
    }

    /// What a person hears. What nobody had words for goes to the log here.
    fn told(self, call: &'static str) -> ApiError {
        match self {
            Self::Refused(refusal) => refusal,
            Self::Service(error) => {
                log_failure("service_did_not_answer", &error, json!({ "call": call }));
                error.words()
            }
            Self::Broken(_) => {
                let id = log_failure("request_failed", &self, json!({ "call": call }));
                let words = "AIHawk cannot do this right now. Try again in a minute.";
                ApiError::new(503, "unavailable", words).with(Extra {
                    error_id: Some(id.to_string()),
                    ..Extra::default()
                })
            }
        }
    }
}

/// The answer to a call from outside, whichever it was. `call` names it in the log.
pub fn told<T>(call: &'static str, answer: Result<T>) -> Reply<T> {
    answer.map_err(|error| error.told(call))
}

#[cfg(test)]
mod tests {
    use store::testing::heard;

    use super::*;
    use crate::service::twin::refusal;

    fn breaks() -> Result<()> {
        serde_json::from_str::<()>("\"jane.doe@example.com")?; // here
        Ok(())
    }

    #[test]
    fn what_broke_is_in_the_log_by_its_place_and_the_person_gets_its_number() {
        let told = told("inbox", breaks()).unwrap_err();
        assert_eq!((told.status, told.code.as_str()), (503, "unavailable"));
        assert_eq!(told.message, "AIHawk cannot do this right now. Try again in a minute.");
        let [line] = &heard()[..] else { panic!("one line") };
        assert_eq!(
            (&line["event"], &line["call"]),
            (&json!("request_failed"), &json!("inbox"))
        );
        assert_eq!(line["id"], json!(told.extra.error_id));
        let here = include_str!("error.rs")
            .lines()
            .position(|line| line.ends_with("?; // here"))
            .unwrap()
            + 1;
        assert_eq!(line["where"], format!("{}:{here}", file!()));
        assert!(!line.to_string().contains("jane"), "{line}");
    }

    #[test]
    fn a_refusal_goes_out_as_it_is_and_the_services_in_our_words() {
        let ours = ApiError::new(404, "key_not_found", "This device is not signed in any more.");
        assert_eq!(told::<()>("keys", Err(ours.clone().into())), Err(ours));
        assert_eq!(heard(), Vec::<serde_json::Value>::new());
        let theirs = told::<()>("job", Err(refusal(400, "invalid_input").into())).unwrap_err();
        assert_eq!(
            (theirs.status, theirs.code.as_str(), theirs.extra.error_id),
            (503, "unavailable", None)
        );
        let [line] = &heard()[..] else { panic!("one line") };
        assert_eq!(
            (&line["event"], &line["code"]),
            (&json!("service_did_not_answer"), &json!("invalid_input"))
        );
    }
}
