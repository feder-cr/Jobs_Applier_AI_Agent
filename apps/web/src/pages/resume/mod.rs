//! The resume: the one a person writes, and its versions for one job each.
mod background;
mod builder;
mod desk;
mod form;
mod kept;
mod paper;
mod version;
mod words;

pub use background::{Background, use_checking};
pub use builder::Resume;
pub use version::ResumeForJob;
