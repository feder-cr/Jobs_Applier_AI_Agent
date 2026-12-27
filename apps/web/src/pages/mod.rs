//! The pages, one file for each or for a few that belong together.
pub mod ai;
mod files;
mod lost;
mod sign_in;
#[cfg(feature = "server")]
mod still;
#[cfg(not(feature = "server"))]
#[path = "still/elsewhere.rs"]
mod still;
mod unwritten;

pub use lost::{NotFound, Whole};
pub use still::{Privacy, Start, Terms};
pub use unwritten::*;

use crate::address::Said;
use crate::split::split;
use dioxus::prelude::*;

split! {
    SignIn = "sign_in" sign_in::SignIn, sign_in_page(next: Option<Said>), SIGN_IN;
}
