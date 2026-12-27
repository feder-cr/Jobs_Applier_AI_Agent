//! AI apps that a person lets in, over OAuth and MCP.
#![expect(unused_variables, reason = "what is `todo!()` is still to be written")]

use serde::Serialize;
use serde_json::Value;
use store::PersonId;
use url::Url;

use crate::people::Person;
use crate::{Error, Result, Server};

/// The longest query of an app that asks to be let in, in bytes.
pub const LONGEST_REQUEST: usize = 3900;
/// The longest message to `/mcp`, in bytes.
pub const LONGEST_MESSAGE: usize = 512 * 1024;

/// An app, as it registered here or as the document at its id describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    /// The site whose document says who this is. None when nobody but the app itself says so.
    pub site: Option<String>,
}

/// What an app asks the person for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub client: Client,
    pub redirect_uri: String,
    pub state: Option<String>,
    pub challenge: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Asked(Asked),
    /// The app asked wrongly, and this address tells it so.
    Wrong(String),
}

/// Why an app does not get what it asked for. Its code is one of those in RFC 6749 and 7591, and its words are for the
/// app and not for the person.
#[derive(Debug, thiserror::Error)]
pub enum OAuthError {
    #[error("{message}")]
    Refused { code: &'static str, message: String },
    #[error(transparent)]
    Other(#[from] Error),
}

/// Reads the query of `/oauth/authorize`. What is wrong with the app itself is a refusal for the person.
pub async fn read_request(server: &Server, query: &str) -> Result<Request> {
    todo!()
}

/// The person's yes: the address that takes a code back to the app, good for one exchange within a minute.
pub async fn let_in(server: &Server, person: PersonId, asked: &Asked) -> Result<String> {
    todo!()
}

/// The person's no: the address that tells the app.
pub fn turn_away(server: &Server, asked: &Asked) -> String {
    todo!()
}

/// Whether an address is on the computer it is opened on, where any program can answer.
pub fn is_this_computer(address: &Url) -> bool {
    todo!()
}

/// The answer to `/oauth/register`. The id holds, sealed, what the app said, so nothing is stored.
pub fn register(server: &Server, input: &Value) -> Result<Value, OAuthError> {
    todo!()
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Tokens {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: u32,
    pub refresh_token: String,
    pub scope: String,
}

/// The answer to the form an app sends to `/oauth/token`.
pub async fn exchange(server: &Server, form: &str) -> Result<Tokens, OAuthError> {
    todo!()
}

/// What `/.well-known/oauth-protected-resource` says.
pub fn protected_resource(server: &Server) -> Value {
    todo!()
}

/// What `/.well-known/oauth-authorization-server` says.
pub fn authorization_server(server: &Server) -> Value {
    todo!()
}

/// The answer to a request at `/mcp`, whoever sent it.
pub async fn answer(server: &Server, request: http::Request<Vec<u8>>) -> Result<http::Response<Vec<u8>>> {
    todo!()
}

/// The person who let this app in, or None when the token is unknown, over or signed out.
pub async fn find_agent(server: &Server, token: &str) -> Result<Option<Person>> {
    todo!()
}

/// For the schedule: what is over leaves nothing behind, and an app that cannot come back leaves the list of devices.
pub async fn sweep_agents(server: &Server) -> Result<()> {
    todo!()
}
