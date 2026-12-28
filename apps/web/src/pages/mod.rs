//! The pages, one file for each or for a few that belong together.
pub mod ai;
mod applications;
pub mod connect;
mod files;
mod given;
mod inbox;
mod jobs;
mod lost;
mod person;
mod resume;
mod sign_in;
#[cfg(feature = "server")]
mod still;
#[cfg(not(feature = "server"))]
#[path = "still/elsewhere.rs"]
mod still;

pub use applications::Beside;
pub use files::PICTURE;
pub use lost::{NotFound, Whole};
pub use still::{About, Privacy, Terms};

use crate::address::{Query, Said};
use crate::split::split;
use dioxus::prelude::*;

split! {
    Jobs = "jobs" jobs::Jobs, jobs_page(query: Query), JOBS;
    SignIn = "sign_in" sign_in::SignIn, sign_in_page(next: Option<Said>), SIGN_IN;
    Applications = "applications" applications::Applications, applications_page(), APPLICATIONS;
    AllApplications = "all_applications" applications::AllApplications, all_applications_page(status: Option<Said>, cursor: Option<Said>), ALL_APPLICATIONS;
    Application = "application" applications::Application, application_page(id: String), APPLICATION;
    Review = "review" applications::Review, review_page(id: String), REVIEW;
    Inbox = "inbox" inbox::Inbox, inbox_page(message: Option<Said>, cursor: Option<Said>), INBOX;
    Consent = "consent" connect::Consent, consent_page(query: Query), CONSENT;
    LinkComputer = "link" connect::LinkComputer, link_page(query: Query), LINK_COMPUTER;
    YourAi = "ai" ai::YourAi, ai_page(), YOUR_AI;
    Connect = "connect" connect::Connect, connect_page(), CONNECT;
    Resume = "resume" resume::Resume, resume_page(), RESUME;
    ResumeForJob = "resume_for" resume::ResumeForJob, resume_for_page(listing: String), RESUME_FOR_JOB;
    Setup = "setup" person::Setup, setup_page(step: Option<Said>, next: Option<Said>), SETUP;
    Profile = "profile" person::Profile, profile_page(), PROFILE;
    Packs = "packs" person::Packs, packs_page(), PACKS;
    PackDone = "pack_done" person::PackDone, pack_done_page(purchase: Option<Said>, status: Option<Said>), PACK_DONE;
    Account = "account" person::Account, account_page(), ACCOUNT;
    You = "you" person::You, you_page(), YOU;
}
