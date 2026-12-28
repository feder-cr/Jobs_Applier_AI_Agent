//! How a command ends that did not do what was asked: in words for the person, as JSON for a program, and as a number for
//! the script that ran it.

use crate::home::{command, key_is_in_the_environment, typed};
use crate::json::one_line;
use crate::wording::OLD_KEY;
use client::{CannotCall, NotSafe, Refusal};
use serde_json::{Map, Value, json};
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Failed = 1,
    WrongUse = 2,
    SignedOut = 3,
    NoneLeft = 4,
}

#[derive(Debug)]
pub enum End {
    /// The API, or the way to it, said no.
    Refused(Refusal),
    /// In a box, because an end is carried through every call and is seldom there.
    Failed(Box<Failure>),
    /// What only the command itself can tell from its options.
    WrongUse(String),
    /// Something in AIHawk's folder or in the environment stands in the way of every command.
    NotStarted(String),
    /// Ctrl+C.
    Aborted { at_a_question: bool },
    /// All was said.
    Quietly(Exit),
}

#[derive(Debug)]
pub struct Failure {
    exit: Exit,
    code: String,
    message: String,
    extra: Map<String, Value>,
}

impl Failure {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            exit: Exit::Failed,
            code: "failed".into(),
            message: message.into(),
            extra: Map::new(),
        }
    }

    pub fn with_exit(self, exit: Exit) -> Self {
        Self { exit, ..self }
    }

    /// `code` is for programs, and stays the same.
    pub fn named(self, code: &str) -> Self {
        Self {
            code: code.into(),
            ..self
        }
    }

    pub fn with(mut self, name: &str, value: Value) -> Self {
        self.extra.insert(name.into(), value);
        self
    }

    pub fn with_all_of(self, extra: Map<String, Value>) -> Self {
        Self { extra, ..self }
    }
}

impl From<Failure> for End {
    fn from(failure: Failure) -> Self {
        Self::Failed(Box::new(failure))
    }
}

impl From<Refusal> for End {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<NotSafe> for End {
    fn from(_: NotSafe) -> Self {
        Self::NotStarted("AIHAWK_API must be an https address, or an http one on this computer".into())
    }
}

impl From<CannotCall> for End {
    fn from(error: CannotCall) -> Self {
        Self::NotStarted(error.to_string())
    }
}

impl From<rusqlite::Error> for End {
    fn from(error: rusqlite::Error) -> Self {
        Self::NotStarted(format!("data/jobs.db in AIHawk's folder cannot be used: {error}"))
    }
}

/// Of a file in AIHawk's folder.
impl From<io::Error> for End {
    fn from(error: io::Error) -> Self {
        Self::NotStarted(format!("AIHawk could not write to its folder: {error}"))
    }
}

impl End {
    /// What is said on stderr, and the number.
    pub fn told(self, as_json: bool, wrong_use: impl FnOnce(&str) -> String) -> (String, u8) {
        let failure = match self {
            Self::Refused(refusal) if refusal.code == "dry_run" => {
                return (typed(&refusal.message, &command()).into(), 0);
            }
            Self::Refused(refusal) => of_refusal(refusal),
            Self::Failed(failure) => *failure,
            Self::WrongUse(words) => return (wrong_use(&words), Exit::WrongUse as u8),
            Self::NotStarted(words) => return (format!("aihawk: {words}"), Exit::Failed as u8),
            // The person's own Ctrl+C stands on the line of a question, and its answer after it.
            Self::Aborted { at_a_question: true } => return ("Aborted!".into(), Exit::Failed as u8),
            Self::Aborted { at_a_question: false } => return ("\nAborted!".into(), Exit::Failed as u8),
            Self::Quietly(exit) => return (String::new(), exit as u8),
        };
        let message = typed(&failure.message, &command()).into_owned();
        let words = if as_json {
            let mut told = json!({ "code": failure.code, "message": message });
            if let Some(told) = told.as_object_mut() {
                told.extend(failure.extra);
            }
            one_line(&told)
        } else {
            message
        };
        (words, failure.exit as u8)
    }
}

fn of_refusal(refusal: Refusal) -> Failure {
    let failure = |message: String| {
        Failure::new(message)
            .named(&refusal.code)
            .with_all_of(*refusal.extra.clone())
    };
    let said = &refusal.message;
    match refusal.code.as_str() {
        "signed_out" if key_is_in_the_environment() => {
            Failure::new(OLD_KEY).named("signed_out").with_exit(Exit::SignedOut)
        }
        "signed_out" => failure(format!("{said} Run: aihawk login")).with_exit(Exit::SignedOut),
        "no_applications_left" => failure(format!("{said} Run: aihawk buy")).with_exit(Exit::NoneLeft),
        _ => failure(said.clone()),
    }
}
