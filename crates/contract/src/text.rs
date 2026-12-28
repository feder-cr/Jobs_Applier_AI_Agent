//! Text a person types into one line.

use garde::{Path, Report, Validate, rules::length::chars};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize};
use std::borrow::Cow;
use std::ops::Deref;

/// What the site has always taken for a blank. Rust and JavaScript differ about two characters: a byte order mark is one
/// only there, and U+0085 only here.
pub fn is_blank(one: char) -> bool {
    one == '\u{feff}' || (one.is_whitespace() && one != '\u{85}')
}

/// Without the blanks at its ends.
pub fn trimmed(text: &str) -> &str {
    text.trim_matches(is_blank)
}

/// What a person types into one line: without the blanks at its ends, and then `MIN` to `MAX` long.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Typed<const MIN: usize, const MAX: usize>(String);

impl<const MIN: usize, const MAX: usize> Typed<MIN, MAX> {
    /// None when it is too short or too long.
    pub fn new(text: &str) -> Option<Self> {
        let text = trimmed(text);
        (MIN..=MAX)
            .contains(&text.chars().count())
            .then(|| Self(text.to_owned()))
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl<const MIN: usize, const MAX: usize> Deref for Typed<MIN, MAX> {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

/// The length is checked with all the other limits, so that a refusal can name everything that is wrong at once.
impl<'de, const MIN: usize, const MAX: usize> Deserialize<'de> for Typed<MIN, MAX> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        Ok(Self(trimmed(&String::deserialize(from)?).to_owned()))
    }
}

impl<const MIN: usize, const MAX: usize> Validate for Typed<MIN, MAX> {
    type Context = ();

    fn validate_into(&self, (): &(), parent: &mut dyn FnMut() -> Path, report: &mut Report) {
        if let Err(error) = chars::apply(&self.0, (MIN, MAX)) {
            report.append(parent(), error);
        }
    }
}

impl<const MIN: usize, const MAX: usize> JsonSchema for Typed<MIN, MAX> {
    fn schema_name() -> Cow<'static, str> {
        format!("Typed{MIN}To{MAX}").into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "minLength": MIN, "maxLength": MAX })
    }
}
