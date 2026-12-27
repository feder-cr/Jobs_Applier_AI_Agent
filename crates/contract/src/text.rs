//! Text as the site has always counted and trimmed it: as JavaScript does. The limits of the contract are lengths in
//! UTF-16, so that nobody's name or resume gets another limit than before.

use garde::{Path, Report, Validate, rules::length::utf16};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize};
use std::borrow::Cow;
use std::ops::Deref;

/// How long JavaScript says a text is.
pub fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Without the blanks at its ends. Rust and JavaScript differ about two characters: a byte order mark is a blank only
/// there, and U+0085 only here.
pub fn trimmed(text: &str) -> &str {
    text.trim_matches(|one: char| one == '\u{feff}' || (one.is_whitespace() && one != '\u{85}'))
}

/// What a person types into one line: without the blanks at its ends, and then `MIN` to `MAX` long.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Typed<const MIN: usize, const MAX: usize>(String);

impl<const MIN: usize, const MAX: usize> Typed<MIN, MAX> {
    /// None when it is too short or too long.
    pub fn new(text: &str) -> Option<Self> {
        let text = trimmed(text);
        (MIN..=MAX).contains(&length(text)).then(|| Self(text.to_owned()))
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
        if let Err(error) = utf16::apply(&self.0, (MIN, MAX)) {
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
