//! The pages, one file for each or for a few that belong together.
mod legal;
mod lost;
mod sign_in;
mod start;
mod unwritten;

pub use legal::{Privacy, Terms};
pub use lost::{Broken, NotFound};
pub use start::Start;
pub use unwritten::*;

use crate::address::Said;
use crate::split::split;
use dioxus::prelude::*;

split! {
    SignIn = "sign-in" sign_in::SignIn, sign_in_page(next: Option<Said>), SIGN_IN;
}
