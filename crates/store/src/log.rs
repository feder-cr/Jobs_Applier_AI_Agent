//! One line of JSON for each thing worth knowing. Never a request's body, an email address, a key, a resume or an answer.
use std::panic::Location;

use chrono::{SecondsFormat, Utc};
use serde_json::{Map, Value, json};
use sqlx::postgres::PgDatabaseError;
use uuid::Uuid;

/// Ids, counts and codes.
pub type Facts = Map<String, Value>;

/// An error as the log may know it. Its text stays out: Postgres and serde_json both quote what they were given.
pub trait Failure {
    /// What kind it is, under `error`, and its codes.
    fn facts(&self) -> Facts;
}

/// `facts` is an object of `json!`.
pub fn log(event: &str, facts: Value) {
    write(event, [facts]);
}

/// Logs an error nobody expected and returns the id that finds the line again.
#[track_caller]
pub fn log_failure(event: &str, error: &impl Failure, facts: Value) -> Uuid {
    let id = Uuid::new_v4();
    let place = Location::caller();
    let place = json!({ "where": format!("{}:{}", place.file(), place.line()) });
    write(event, [json!({ "id": id }), facts, place, Value::Object(error.facts())]);
    id
}

fn write<const N: usize>(event: &str, facts: [Value; N]) {
    let mut line = Facts::new();
    line.insert(
        "at".into(),
        Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true).into(),
    );
    line.insert("event".into(), event.into());
    for facts in facts {
        if let Value::Object(facts) = facts {
            line.extend(facts);
        }
    }
    let line = Value::Object(line).to_string();
    println!("{line}");
    #[cfg(any(test, feature = "testing"))]
    crate::testing::hear(&line);
}

/// The facts an error has, without those it has not.
pub fn facts<const N: usize>(facts: [(&str, Option<Value>); N]) -> Facts {
    facts
        .into_iter()
        .filter_map(|(name, value)| Some((name.to_owned(), value?)))
        .collect()
}

impl Failure for sqlx::Error {
    fn facts(&self) -> Facts {
        let kind = match self {
            Self::Database(_) => "database",
            Self::Io(_) => "connection",
            Self::Tls(_) => "certificate",
            Self::PoolTimedOut => "no_connection_free",
            Self::RowNotFound => "row_not_found",
            Self::ColumnDecode { .. } | Self::Decode(_) | Self::ColumnNotFound(_) => "row_does_not_fit",
            _ => "query",
        };
        let theirs = self
            .as_database_error()
            .and_then(|error| error.try_downcast_ref::<PgDatabaseError>());
        let word = |word: Option<&str>| word.map(Value::from);
        facts([
            ("error", Some(kind.into())),
            ("code", word(theirs.map(PgDatabaseError::code))),
            ("table", word(theirs.and_then(PgDatabaseError::table))),
            ("column", word(theirs.and_then(PgDatabaseError::column))),
            ("constraint", word(theirs.and_then(PgDatabaseError::constraint))),
            (
                "cause",
                if let Self::Io(cause) = self {
                    Some(format!("{:?}", cause.kind()).into())
                } else {
                    None
                },
            ),
        ])
    }
}

impl Failure for serde_json::Error {
    fn facts(&self) -> Facts {
        facts([
            ("error", Some("json".into())),
            ("cause", Some(format!("{:?}", self.classify()).into())),
            ("column", Some(self.column().into())),
        ])
    }
}

impl Failure for crate::seal::OpenError {
    fn facts(&self) -> Facts {
        match self {
            Self::NotSealed => facts([("error", Some("not_sealed".into()))]),
            Self::DoesNotOpen => facts([("error", Some("does_not_open".into()))]),
            Self::Strange(error) => error.facts(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::heard;

    #[test]
    fn each_event_is_one_line_of_json() {
        log("applications_refreshed", json!({ "count": 3, "note": "two\nlines" }));
        log("sign_in_code_sent", json!({}));
        let lines = heard();
        assert_eq!(lines.len(), 2);
        assert_eq!(
            [
                &lines[0]["event"],
                &lines[0]["count"],
                &lines[0]["note"],
                &lines[1]["event"]
            ],
            [
                &json!("applications_refreshed"),
                &json!(3),
                &json!("two\nlines"),
                &json!("sign_in_code_sent")
            ]
        );
    }

    #[test]
    fn a_failure_is_logged_with_its_codes_and_its_place_under_the_id_it_returns_without_its_message() {
        let quoting = serde_json::from_str::<u8>(r#""jane.doe@example.com""#).unwrap_err();
        assert!(quoting.to_string().contains("jane.doe"));
        let id = log_failure("request_failed", &quoting, json!({ "path": "/api/v1/keys" }));
        let here = format!("{}:{}", file!(), line!() - 1);
        let line = &heard()[0];
        assert_eq!((&line["id"], &line["path"]), (&json!(id), &json!("/api/v1/keys")));
        assert_eq!((&line["error"], &line["cause"]), (&json!("json"), &json!("Data")));
        assert_eq!(line["where"], json!(here));
        assert!(!line.to_string().contains("jane.doe"));
    }
}
