//! An app asks to be let in, and the person says yes or no on `/oauth/authorize`. What is wrong with the request itself
//! is told to the app, but only at an address it gave before: anything else is told to the person, and leads nowhere.

use contract::ApiError;
use store::PersonId;
use store::seal::{hash_secret, random_secret};
use url::{Url, form_urlencoded};

use super::clients::{Client, read_client};
use super::metadata::{is_ours, issuer, mcp_url};
use crate::{Error, Result, Server};

/// The longest query of an app that asks to be let in, in bytes. Longer ones do not survive the way through signing in.
pub const LONGEST_REQUEST: usize = 3900;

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

/// The fields of a query or of a form.
pub(super) struct Fields(Vec<(String, String)>);

/// A field came more than once, and nobody can say which of them is meant.
pub(super) struct Twice;

impl Fields {
    pub fn read(text: &str) -> Self {
        Self(form_urlencoded::parse(text.as_bytes()).into_owned().collect())
    }

    pub fn all(&self, name: &str) -> impl Iterator<Item = &str> {
        let named = self.0.iter().filter(move |(known, _)| known == name);
        named.map(|(_, value)| value.as_str())
    }

    pub fn one(&self, name: &str) -> Result<Option<&str>, Twice> {
        let mut all = self.all(name);
        let one = all.next();
        if all.next().is_some() { Err(Twice) } else { Ok(one) }
    }

    /// How long it is when it is written the way a browser writes it.
    fn length(&self) -> usize {
        let mut written = form_urlencoded::Serializer::new(String::new());
        written.extend_pairs(&self.0).finish().len()
    }
}

fn broken() -> Error {
    let words = "This link is not complete. Go back to the app and connect AIHawk again.";
    ApiError::new(400, "invalid_request", words).into()
}

impl From<Twice> for Error {
    fn from(_: Twice) -> Self {
        broken()
    }
}

/// Reads the query of `/oauth/authorize`. What is wrong with the app itself is a refusal for the person. The page there
/// reads it, and whoever takes the person's answer reads it again and trusts nothing the page sends along.
pub async fn read_request(server: &Server, query: &str) -> Result<Request> {
    let query = Fields::read(query);
    let there = |value: &&str| !value.is_empty();
    let client_id = query.one("client_id")?.filter(there).ok_or_else(broken)?;
    let redirect_uri = query.one("redirect_uri")?.filter(there).ok_or_else(broken)?;
    if query.length() > LONGEST_REQUEST {
        return Err(broken());
    }
    let client = read_client(server, client_id).await?;
    if !client.may_be_answered_at(redirect_uri) {
        let words = format!(
            "{} wants the answer sent to an address it did not name before, so AIHawk stopped here.",
            client.name
        );
        return Err(ApiError::new(400, "invalid_redirect_uri", words).into());
    }

    let state = query.one("state")?;
    let wrong = |error: &str, words: &str| {
        let says = [
            ("error", Some(error)),
            ("error_description", Some(words)),
            ("state", state),
        ];
        Ok(Request::Wrong(answer(server, redirect_uri, &says)))
    };
    let challenge = query.one("code_challenge")?.unwrap_or_default();
    if query.one("response_type")? != Some("code") {
        return wrong("unsupported_response_type", "Only response_type=code is known.");
    }
    if query.one("code_challenge_method")? != Some("S256") || !is_challenge(challenge) {
        let words = "Send a code_challenge with code_challenge_method=S256.";
        return wrong("invalid_request", words);
    }
    if !query.all("resource").all(|resource| is_ours(server, resource)) {
        let words = format!("The only resource here is {}.", mcp_url(server));
        return wrong("invalid_target", &words);
    }
    Ok(Request::Asked(Asked {
        redirect_uri: redirect_uri.into(),
        state: state.map(Into::into),
        challenge: challenge.into(),
        client,
    }))
}

/// A SHA-256 in base64url.
fn is_challenge(text: &str) -> bool {
    let known = |one: u8| one.is_ascii_alphanumeric() || matches!(one, b'_' | b'-');
    text.len() == 43 && text.bytes().all(known)
}

/// The person's yes: the address that takes a code back to the app, good for one exchange within a minute.
pub async fn let_in(server: &Server, person: PersonId, asked: &Asked) -> Result<String> {
    let code = random_secret();
    sqlx::query(
        "INSERT INTO oauth_codes (hash, person_id, client_id, client_name, redirect_uri, code_challenge, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, now() + interval '60 seconds')",
    )
    .bind(hash_secret(&code))
    .bind(person)
    .bind(&asked.client.id)
    .bind(&asked.client.name)
    .bind(&asked.redirect_uri)
    .bind(&asked.challenge)
    .execute(&server.db)
    .await?;
    let says = [("code", Some(code.as_str())), ("state", asked.state.as_deref())];
    Ok(answer(server, &asked.redirect_uri, &says))
}

/// The person's no: the address that tells the app.
pub fn turn_away(server: &Server, asked: &Asked) -> String {
    let says = [
        ("error", Some("access_denied")),
        ("error_description", Some("The person said no.")),
        ("state", asked.state.as_deref()),
    ];
    answer(server, &asked.redirect_uri, &says)
}

/// Every answer says who it is from (RFC 9207), so that an app talking to several servers cannot mix them up.
fn answer(server: &Server, to: &str, says: &[(&str, Option<&str>)]) -> String {
    let mut address = Url::parse(to).expect("nobody is asked before the address for the answer was read");
    let issuer = issuer(server);
    let says = says.iter().filter_map(|(name, value)| Some((*name, (*value)?)));
    let says: Vec<_> = says.chain([("iss", issuer.as_str())]).collect();
    // The address can have a query of its own. What it says in our place does not count.
    let is_said = |name: &str| says.iter().any(|(said, _)| *said == name);
    let of_its_own: Vec<_> = address
        .query_pairs()
        .into_owned()
        .filter(|(name, _)| !is_said(name))
        .collect();
    address
        .query_pairs_mut()
        .clear()
        .extend_pairs(of_its_own)
        .extend_pairs(says);
    address.into()
}
