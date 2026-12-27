//! AI apps that a person lets in, over OAuth and MCP.

mod authorize;
mod clients;
mod document;
mod metadata;
mod tokens;
mod words;

use crate::{Error, Result, Server};

pub use authorize::{Asked, LONGEST_REQUEST, Request, let_in, read_request, turn_away};
pub use clients::{Client, is_this_computer, register};
pub use metadata::{authorization_server, protected_resource};
pub use tokens::{Tokens, exchange, find_agent, sweep_agents};

/// The longest message to `/mcp`, in bytes.
pub const LONGEST_MESSAGE: usize = 512 * 1024;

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
    fn refused(code: &'static str, message: impl Into<String>) -> Self {
        let message = message.into();
        Self::Refused { code, message }
    }
}

/// The answer to a request at `/mcp`, whoever sent it.
pub async fn answer(_: &Server, _: http::Request<Vec<u8>>) -> Result<http::Response<Vec<u8>>> {
    todo!()
}

#[cfg(test)]
mod tests;
