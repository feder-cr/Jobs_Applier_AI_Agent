//! The pages, one file for each or for a few that belong together.
pub mod ai;
pub mod connect;
mod files;
mod lost;
mod person;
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

use crate::address::{Query, Said};
use crate::split::split;
use dioxus::prelude::*;

split! {
    SignIn = "sign_in" sign_in::SignIn, sign_in_page(next: Option<Said>), SIGN_IN;
    Consent = "consent" connect::Consent, consent_page(query: Query), CONSENT;
    LinkComputer = "link" connect::LinkComputer, link_page(query: Query), LINK_COMPUTER;
    YourAi = "ai" ai::YourAi, ai_page(), YOUR_AI;
    Connect = "connect" connect::Connect, connect_page(), CONNECT;
    Setup = "setup" person::Setup, setup_page(step: Option<Said>), SETUP;
    Profile = "profile" person::Profile, profile_page(), PROFILE;
    Packs = "packs" person::Packs, packs_page(), PACKS;
    PackDone = "pack_done" person::PackDone, pack_done_page(purchase: Option<Said>, status: Option<Said>), PACK_DONE;
    Account = "account" person::Account, account_page(), ACCOUNT;
    You = "you" person::You, you_page(), YOU;
}
