//! Every refusal, whichever door it came through.

use crate::account::MissingPart;
use crate::ids::QuestionId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A refusal. `message` is written for the job seeker and can be shown as it is, `code` is for programs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct ApiError {
    /// The HTTP status. 0 when the site was never reached.
    pub status: u16,
    pub code: String,
    pub message: String,
    /// In a box, because a refusal is carried through every call and is seldom there.
    #[serde(default)]
    pub extra: Box<Extra>,
}

/// What a refusal says beside its words. What is not there is left out of the JSON.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Extra {
    /// When it can work again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<i64>,
    /// How often a code can still be typed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tries_left: Option<i64>,
    /// What is wrong, by the path of the field: "details.phone", "jobs.0.listingId".
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    /// What is wrong in a filled-in form or in a resume.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<Problem>,
    /// What the profile still needs before the first application.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<MissingPart>,
    /// The question whose answer is refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question_id: Option<QuestionId>,
    /// Characters a resume cannot be printed with.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<String>,
    /// The line in the log that tells more, when it was our fault.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    #[serde(flatten)]
    pub at: Place,
    pub message: String,
}

/// Where a problem is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// A line of the employer's form.
    FieldId(crate::ids::FieldId),
    /// A value of the resume: "work.0.highlights.2".
    Path(String),
}

impl ApiError {
    pub fn new(status: u16, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
            extra: Extra::default(),
        }
    }

    pub fn with(self, extra: Extra) -> Self {
        Self {
            extra: Box::new(extra),
            ..self
        }
    }

    /// The body of the answer over HTTP, where the status is not repeated and the extra facts stand beside the words.
    pub fn body(&self) -> Value {
        let mut body = json!(self.extra);
        body["code"] = json!(self.code);
        body["message"] = json!(self.message);
        body
    }

    /// Reads such a body. None when it is not one of ours.
    pub fn from_body(status: u16, body: &Value) -> Option<Self> {
        let text = |name: &str| body[name].as_str().map(str::to_owned);
        // A fact in a shape that a newer site has must not hide the words.
        let extra = Extra::deserialize(body).unwrap_or_default();
        Some(Self {
            status,
            code: text("code")?,
            message: text("message")?,
            extra,
        })
    }
}
