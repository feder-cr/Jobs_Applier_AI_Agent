//! What the crate does, seen from outside.

mod changes;
#[cfg(feature = "read")]
mod facts;
#[cfg(feature = "read")]
mod read;
mod tailored;
