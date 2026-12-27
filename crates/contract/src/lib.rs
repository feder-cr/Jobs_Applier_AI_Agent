//! What every client and the server say to each other: types, their limits, errors, and the traits the pages are written
//! against. The HTTP API answers exactly these shapes; clients ignore fields they do not know.
//!
//! # Left out, or null
//!
//! JSON knows two kinds of nothing, and installed programs depend on which one they get:
//!
//! - `Option<T>` in an answer is written as `null` and never left out: [`Job::salary`]. When it is read it has to be
//!   there, too.
//! - `Option<T>` in what a client sends, and in the few answers that say so, is left out when it is `None`:
//!   [`JobSearch::title`]. Sending `null` for it is refused.
//! - `Option<Option<T>>` tells all three apart: `None` leaves the field out, which changes nothing, and `Some(None)` is
//!   `null`, which empties it: [`DetailsPatch::city`], [`ResumeDraftInput::replaces`].
//!
//! The macro in `shape.rs` holds this for every type: the fields are declared as `x: T | null`, `x?: T` and
//! `x?: T | null`.
//!
//! # Limits
//!
//! Types that come from outside carry their limits, and [`read()`] is the way in: it gives a value that fits, or says
//! which fields do not. Texts are counted in characters (`chars()`), which is what zod does: an emoji is one.

mod account;
mod ai;
mod api;
mod applications;
mod error;
mod ids;
mod jobs;
mod link;
mod mail;
mod profile;
mod read;
mod resume;
mod shape;
mod text;
mod time;
mod values;
mod ways;

pub use account::*;
pub use ai::*;
pub use api::*;
pub use applications::*;
pub use error::*;
pub use ids::*;
pub use jobs::*;
pub use link::*;
pub use mail::*;
pub use profile::*;
pub use read::{Misfit, read, whole_numbers};
pub use resume::*;
pub use text::{Typed, is_blank, trimmed};
pub use time::Time;
pub use values::{FieldValue, Is, JobUrl, No, Words, Yes};
pub use ways::{Filter, WayOut};

pub const MAX_JOBS_PER_APPLY: usize = 25;
pub const MAX_RESUME_BYTES: usize = 4 * 1024 * 1024;
