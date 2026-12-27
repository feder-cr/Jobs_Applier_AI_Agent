//! Small values and checks that the shapes share.

use crate::text::{length, trimmed};
use crate::time::Time;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Number;
use std::borrow::Cow;

/// `true` or `false` in the type, for a field that can only be the one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Is<const B: bool>;
pub type Yes = Is<true>;
pub type No = Is<false>;

impl<const B: bool> Serialize for Is<B> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_bool(B)
    }
}

impl<'de, const B: bool> Deserialize<'de> for Is<B> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let same = bool::deserialize(from)? == B;
        same.then_some(Self)
            .ok_or_else(|| D::Error::custom(format_args!("this has to be {B}")))
    }
}

impl<const B: bool> JsonSchema for Is<B> {
    fn schema_name() -> Cow<'static, str> {
        if B { "Yes".into() } else { "No".into() }
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "boolean", "const": B })
    }
}

/// An answer in a form, as the form has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(inline, description = "")]
pub enum FieldValue {
    Text(String),
    Number(Number),
    Flag(bool),
    List(Vec<String>),
}

/// One text or several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
#[schemars(inline, description = "")]
pub enum Words {
    One(String),
    Several(Vec<String>),
}

impl From<Words> for FieldValue {
    fn from(words: Words) -> Self {
        match words {
            Words::One(text) => Self::Text(text),
            Words::Several(texts) => Self::List(texts),
        }
    }
}

type Checked = Result<(), garde::Error>;

fn fits(good: bool, otherwise: &str) -> Checked {
    if good {
        Ok(())
    } else {
        Err(garde::Error::new(otherwise))
    }
}

/// A UUID with a version the standard knows, or the ones that are all 0 or all f.
pub(crate) fn uuid(id: &impl AsRef<str>, (): &()) -> Checked {
    let id = id.as_ref();
    let shaped = id.len() == 36
        && id.bytes().enumerate().all(|(at, one)| match at {
            8 | 13 | 18 | 23 => one == b'-',
            14 => matches!(one, b'1'..=b'8'),
            19 => matches!(one, b'8' | b'9' | b'a' | b'b' | b'A' | b'B'),
            _ => one.is_ascii_hexdigit(),
        });
    let plain = [
        "00000000-0000-0000-0000-000000000000",
        "ffffffff-ffff-ffff-ffff-ffffffffffff",
    ];
    fits(shaped || plain.contains(&id), "This is no UUID.")
}

pub(crate) const MONTH: &str = r"^\d{4}(-\d{2})?$";

/// A year or a year and a month, as JSON Resume has them: "2022" or "2022-03". What [`MONTH`] says.
pub(crate) fn month(date: &Option<String>, (): &()) -> Checked {
    let good = date.as_deref().is_none_or(|date| {
        (date.len() == 4 || date.len() == 7)
            && date
                .bytes()
                .enumerate()
                .all(|(at, one)| if at == 4 { one == b'-' } else { one.is_ascii_digit() })
    });
    fits(good, "This is no year and month.")
}

/// A moment in UTC to the second at least: "2026-12-24T09:30:00.000Z".
pub(crate) fn moment(at: &Option<Option<Time>>, (): &()) -> Checked {
    let Some(Some(at)) = at else { return Ok(()) };
    let text = at.as_str();
    // chrono is more forgiving about the letters between the numbers, and knows a 60th second.
    let written = text.is_ascii()
        && text.len() >= 20
        && text.as_bytes()[10] == b'T'
        && &text[17..19] != "60"
        && text.ends_with('Z');
    fits(written && at.utc().is_some(), "This is no moment in UTC.")
}

/// What a person changed in a form.
pub(crate) fn edited(value: &Option<FieldValue>, (): &()) -> Checked {
    match value {
        Some(FieldValue::Text(text)) => fits(length(text) <= 10_000, "This is too long."),
        Some(FieldValue::List(texts)) => listed(texts, 200, 1000),
        _ => Ok(()),
    }
}

pub(crate) fn answered(value: &Words, (): &()) -> Checked {
    match value {
        Words::One(text) => fits(length(text) <= 3000, "This is too long."),
        Words::Several(texts) => listed(texts, 100, 3000),
    }
}

fn listed(texts: &[String], most: usize, longest: usize) -> Checked {
    fits(texts.len() <= most, "These are too many.")?;
    fits(
        texts.iter().all(|text| length(text) <= longest),
        "One of these is too long.",
    )
}

/// The address of a job, without the blanks around it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct JobUrl(String);

impl JobUrl {
    pub fn new(address: &str) -> Self {
        // An address copied from a mail can be broken over two lines.
        Self(trimmed(address).replace(['\t', '\n', '\r'], ""))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for JobUrl {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        Ok(Self::new(&String::deserialize(from)?))
    }
}

impl JsonSchema for JobUrl {
    fn schema_name() -> Cow<'static, str> {
        "JobUrl".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({ "type": "string", "maxLength": 2048, "format": "uri" })
    }
}

pub(crate) fn address(url: &JobUrl, (): &()) -> Checked {
    fits(
        length(url.as_str()) <= 2048 && url::Url::parse(url.as_str()).is_ok(),
        "This is no web address.",
    )
}
