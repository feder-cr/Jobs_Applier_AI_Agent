//! The site's API with a person's key: the traits of `contract` over `/api/v1`, for the terminal now and the phones later.
//!
//! [`calls`] has every address once, with what goes there and what comes back. A [`Door`] makes the calls. Whoever wants
//! the traits takes a [`Site`]; whoever prints an answer as it came, or links a computer, asks the door itself.

pub mod calls;
mod door;
mod outside;
mod plain;
mod site;

pub use calls::Call;
pub use door::{Answer, Door, NotSafe, Refusal};
pub use outside::{CannotCall, outside};
pub use plain::{is_control, read_json};
pub use site::{Person, Site};
