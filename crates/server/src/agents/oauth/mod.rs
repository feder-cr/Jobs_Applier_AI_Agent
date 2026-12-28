//! Who lets an app in, and how: OAuth 2.1 with PKCE, for apps that keep no secret.

mod authorize;
mod clients;
mod document;
mod metadata;
mod tokens;

use crate::Error;

pub use authorize::{Asked, LONGEST_REQUEST, Request, let_in, read_request, turn_away};
pub use clients::{Client, is_this_computer};
pub use tokens::sweep_agents;

pub use clients::register;
pub use metadata::{SCOPE, authorization_server, issuer, protected_resource, resource_metadata_url};
pub use tokens::{exchange, find_agent};

/// Why an app does not get what it asked for. Its code is one of those in RFC 6749 and 7591, and its words are for the
/// app and not for the person.
#[derive(Debug, thiserror::Error)]
pub enum OAuthError {
    #[error("{message}")]
    Refused { code: &'static str, message: String },
    #[error(transparent)]
    Other(#[from] Error),
}

impl OAuthError {
    pub fn refused(code: &'static str, message: impl Into<String>) -> Self {
        let message = message.into();
        Self::Refused { code, message }
    }
}

#[cfg(test)]
mod tests;
