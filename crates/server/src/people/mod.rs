//! Who someone is: signing in, their devices, their profile, and what the site offers them.

mod account;
mod details;
mod keys;
mod mailbox;
mod offer;
mod profile;
mod sign_in;

pub use account::read_account;
pub use details::{Known, is_email, patched, web_address};
pub use keys::{NewKey, Person, Scope, create_key, find_key, list_keys, revoke_key, sweep_keys};
pub use offer::{FREE_APPLICATIONS, PRICE_CENTS, TERMS_VERSION, read_offer};
pub use profile::{change_profile, read_profile, update_profile};
pub use sign_in::{start_sign_in, verify_sign_in};

#[cfg(test)]
mod tests;
