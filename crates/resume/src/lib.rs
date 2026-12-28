//! A resume as data: read from a PDF, checked against the first one, and changed for a job.

mod amounts;
mod changes;
mod countries;
mod document;
mod letters;
mod names;
mod pattern;
#[cfg(feature = "read")]
pub mod read;
pub mod samples;
mod tailored;
mod words;

pub use changes::{Kind, Piece, change_key, changes_between, without_changes, word_changes};
pub use document::*;
pub use tailored::check_tailored;
