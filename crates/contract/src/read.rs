//! The one door for what comes from outside: the right shape and within its limits, or a refusal that says where.

use crate::{ApiError, Extra};
use garde::Validate;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeMap;

/// What does not fit, by the path of the field as JSON has it: "jobs.0.listingId".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("does not fit: {fields:?}")]
pub struct Misfit {
    pub fields: BTreeMap<String, String>,
}

/// Reads a value of the contract. A field of another kind than it should be stops the reading, so it is named alone;
/// limits that are passed are all named at once.
pub fn read<T: DeserializeOwned + Validate<Context = ()>>(input: Value) -> Result<T, Misfit> {
    let read: T = serde_path_to_error::deserialize(input).map_err(|error| Misfit {
        fields: [(path(&error.path().to_string()), error.inner().to_string())].into(),
    })?;
    match read.validate() {
        Ok(()) => Ok(read),
        Err(report) => {
            let fields = report
                .iter()
                .map(|(at, error)| (path(&at.to_string()), error.to_string()))
                .collect();
            Err(Misfit { fields })
        }
    }
}

/// How a request that does not fit is refused, unless its route has better words.
impl From<Misfit> for ApiError {
    fn from(Misfit { fields }: Misfit) -> Self {
        let words = "Something in this request is missing or wrong. Check it and try again.";
        Self::new(400, "invalid_request", words).with(Extra {
            fields,
            ..Extra::default()
        })
    }
}

/// "jobs[0].listing_id", as Rust says it, as "jobs.0.listingId".
fn path(rust: &str) -> String {
    let mut json = String::with_capacity(rust.len());
    let mut upper = false;
    for one in rust.chars() {
        match one {
            '_' => upper = true,
            ']' => {}
            '[' => json.push('.'),
            _ if upper => {
                json.push(one.to_ascii_uppercase());
                upper = false;
            }
            _ => json.push(one),
        }
    }
    json.trim_start_matches('.').to_owned()
}
