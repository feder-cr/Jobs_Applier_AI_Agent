//! A moment, kept as the text it travels as.

use chrono::{DateTime, SecondsFormat, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A moment in ISO 8601, exactly as it came: some come from employers' systems, and go on as they are.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(inline, description = "")]
pub struct Time(String);

impl Time {
    pub fn new(iso: impl Into<String>) -> Self {
        Self(iso.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The moment itself. None when it is not written as one.
    pub fn utc(&self) -> Option<DateTime<Utc>> {
        self.0.parse().ok()
    }
}

/// As JavaScript writes it, which is what the site has always sent: "2026-12-24T09:30:00.000Z".
impl From<DateTime<Utc>> for Time {
    fn from(at: DateTime<Utc>) -> Self {
        Self(at.to_rfc3339_opts(SecondsFormat::Millis, true))
    }
}

impl fmt::Display for Time {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(&self.0)
    }
}
