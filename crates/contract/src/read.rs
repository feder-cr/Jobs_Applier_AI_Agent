//! The one door for what comes from outside: the right shape and within its limits, or a refusal that says where.

use crate::{ApiError, Extra};
use garde::Validate;
use serde::de::DeserializeOwned;
use serde_json::{Number, Value};
use std::collections::BTreeMap;

/// What does not fit, by the path of the field as JSON has it: "jobs.0.listingId".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("does not fit: {fields:?}")]
pub struct Misfit {
    pub fields: BTreeMap<String, String>,
}

/// Reads a value of the contract. A field of another kind than it should be stops the reading, so it is named alone;
/// limits that are passed are all named at once.
pub fn read<T: DeserializeOwned + Validate<Context = ()>>(mut input: Value) -> Result<T, Misfit> {
    whole_numbers(&mut input);
    let read: T = serde_path_to_error::deserialize(input).map_err(|error| {
        let (mut at, words) = (error.path().to_string(), error.inner().to_string());
        // Its place is where it is missing, and its name is only in the words.
        if let Some(missing) = words.strip_prefix("missing field `") {
            at = format!("{at}.{}", missing.trim_end_matches('`'));
        }
        Misfit {
            fields: [(path(&at), words)].into(),
        }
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

/// 10.0 as 10. JSON has one kind of number, and programs in other languages write a whole one that way. Beyond what a
/// double holds exactly, none counts as whole.
pub fn whole_numbers(value: &mut Value) {
    const MOST: f64 = 9_007_199_254_740_991.0;
    match value {
        Value::Array(items) => items.iter_mut().for_each(whole_numbers),
        Value::Object(fields) => fields.values_mut().for_each(whole_numbers),
        Value::Number(number) => {
            let read = number.as_f64().unwrap_or(f64::INFINITY);
            let is_whole = read.fract() == 0.0 && read.abs() <= MOST;
            let whole = is_whole.then(|| Number::from(read as i64));
            if let Some(read) = whole.or_else(|| Number::from_f64(read)) {
                *number = read;
            }
        }
        Value::Null | Value::Bool(_) | Value::String(_) => {}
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
