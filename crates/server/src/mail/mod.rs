//! What companies write to a person, and what AIHawk writes to them. The deletion of their data is here too, because it
//! ends in the same place.

mod delete_data;
mod email;
mod inbox;
mod new_mail;
mod news;

pub use delete_data::{delete_data, finish_deletions};
pub use email::{Email, EmailError, send_email};
pub(crate) use inbox::still_deleting;
pub use inbox::{address_for, read_inbox, read_message};
pub use new_mail::fetch_new;
pub use news::tell_people;

#[cfg(test)]
mod tests;
