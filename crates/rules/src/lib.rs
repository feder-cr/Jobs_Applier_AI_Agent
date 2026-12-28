//! Rules without a screen or a server: search in the address, forms, the saver, words, places, what an AI is asked.
//!
//! Everything here is pure: it takes values and gives values. What needs a clock, a timer, a place to keep something or
//! an answer from the server is handed in.

pub mod ai_tasks;
pub mod ai_work;
pub mod answer;
pub mod countries;
pub mod details;
pub mod kept_work;
pub mod links;
pub mod look;
pub mod mail;
pub mod next;
pub mod offer;
pub mod origin;
pub mod pdf;
pub mod questions;
pub mod resume_form;
pub mod review_form;
pub mod saver;
pub mod search;
pub mod start_steps;
pub mod words;
