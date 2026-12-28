//! The apps that ask to be let in. One names itself with the address of a document it publishes, or registers first. A
//! registration is not kept here: its client id is what it said, sealed, so there is nothing to flood and nothing to
//! expire.

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use chrono::Utc;
use contract::ApiError;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use store::log::log_failure;
use store::seal::{Owner, Purpose};
use store::text::clean_line;
use url::{Position, Url};

use super::OAuthError;
use super::document::{NotRead, document_url, public_only, read_document};
use crate::agents::first;
use crate::{Result, Server};

/// "<name> (MCP)" has to fit the name of a device.
const LONGEST_NAME: usize = 50;
const LONGEST_ID: usize = 2000;

/// An app, as it registered here or as the document at its id describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    /// The site whose document says who this is. None when nobody but the app itself says so.
    pub site: Option<String>,
}

#[derive(Deserialize)]
struct Names {
    #[serde(default, deserialize_with = "given")]
    client_name: Option<String>,
    redirect_uris: Vec<String>,
}

#[derive(Deserialize)]
struct Document {
    client_id: String,
    #[serde(default, deserialize_with = "given")]
    token_endpoint_auth_method: Option<String>,
    #[serde(default, deserialize_with = "given")]
    token_endpoint_auth_methods_supported: Option<Vec<String>>,
    #[serde(flatten)]
    names: Names,
}

/// What may be left out, and is not `null` then.
fn given<'de, T: Deserialize<'de>, D: Deserializer<'de>>(from: D) -> Result<Option<T>, D::Error> {
    T::deserialize(from).map(Some)
}

impl Names {
    fn fit(&self) -> bool {
        (1..=20).contains(&self.redirect_uris.len()) && self.redirect_uris.iter().all(|one| one.chars().count() <= 500)
    }

    fn name(&self) -> Option<String> {
        let name = clean_line(self.client_name.as_deref()?);
        let name = first(&name, LONGEST_NAME);
        (!name.is_empty()).then(|| name.to_owned())
    }

    fn addresses(self) -> Vec<String> {
        let mut addresses = self.redirect_uris;
        addresses.retain(|address| can_redirect_to(address).is_some());
        addresses
    }
}

/// The answer to `/oauth/register`, dynamic registration as RFC 7591 has it. It says what was taken: every app is a
/// public client here.
pub fn register(server: &Server, input: &Value) -> Result<Value, OAuthError> {
    let refused = |code, words| Err(OAuthError::refused(code, words));
    let names = Names::deserialize(input).ok().filter(Names::fit);
    let Some(names) = names.filter(|_| input.is_object()) else {
        let named_well = input.is_object() && input.get("client_name").is_none_or(Value::is_string);
        let about = if named_well {
            "invalid_redirect_uri"
        } else {
            "invalid_client_metadata"
        };
        return refused(about, "Send client_name and one to twenty redirect_uris as JSON.");
    };
    let name = names.name().unwrap_or_else(|| "An app".into());
    let redirect_uris = names.addresses();
    if redirect_uris.is_empty() {
        let words = "A redirect URI is https, or http on localhost or 127.0.0.1.";
        return refused("invalid_redirect_uri", words);
    }
    let secret = &server.settings.secret;
    let id = secret.seal_json(Purpose::OauthClient, Owner::Nobody, &(&name, &redirect_uris));
    let id = BASE64_URL_SAFE_NO_PAD.encode(id);
    if id.len() > LONGEST_ID {
        return refused("invalid_client_metadata", "This is too much to register.");
    }
    Ok(json!({
        "client_id": id,
        "client_id_issued_at": Utc::now().timestamp(),
        "client_name": name,
        "redirect_uris": redirect_uris,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    }))
}

pub(super) async fn read_client(server: &Server, id: &str) -> Result<Client> {
    let is_address = |scheme: &str| {
        id.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    if is_address("http:") || is_address("https:") {
        return published(id, async |address| read_document(&public_only()?, address).await).await;
    }
    let secret = &server.settings.secret;
    let opened = BASE64_URL_SAFE_NO_PAD.decode(id).ok().and_then(|sealed| {
        secret
            .open_json::<(String, Vec<String>)>(Purpose::OauthClient, Owner::Nobody, &sealed)
            .ok()
    });
    let Some((name, redirect_uris)) = opened else {
        let words = "AIHawk does not know this app. Remove AIHawk there and add it again.";
        return Err(ApiError::new(400, "invalid_client", words).into());
    };
    Ok(Client {
        id: id.into(),
        name,
        redirect_uris,
        site: None,
    })
}

/// The app whose document is at this address.
async fn published(id: &str, read: impl AsyncFnOnce(Url) -> Result<Value, NotRead>) -> Result<Client> {
    let unreadable = || {
        ApiError::new(
            400,
            "invalid_client",
            "AIHawk cannot read what this app says about itself.",
        )
    };
    let address = document_url(id).ok_or_else(unreadable)?;
    let site = address[Position::BeforeHost..Position::AfterPort].to_owned();
    let document = read(address).await.map_err(|error| {
        log_failure("client_document_not_read", &error, json!({ "host": &site }));
        unreadable()
    })?;
    let document = Document::deserialize(&document).ok();
    let document = document.filter(|document| document.client_id == id && document.names.fit());
    let Document {
        token_endpoint_auth_method: likes,
        token_endpoint_auth_methods_supported: knows,
        names,
        ..
    } = document.ok_or_else(unreadable)?;
    // An app can list several ways to prove who it is, and name the one it likes best. It has to know ours, which is
    // none.
    let ours = "none";
    let knows_ours = match knows {
        Some(ways) => ways.iter().any(|way| way == ours),
        None => likes.is_none_or(|way| way == ours),
    };
    if !knows_ours {
        return Err(unreadable().into());
    }
    Ok(Client {
        id: id.into(),
        name: names.name().unwrap_or_else(|| site.clone()),
        redirect_uris: names.addresses(),
        site: Some(site),
    })
}

/// Whether an address is on the computer it is opened on, where any program can answer.
pub fn is_this_computer(address: &Url) -> bool {
    address.scheme() == "http" && matches!(address.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn can_redirect_to(address: &str) -> Option<Url> {
    let url = Url::parse(address).ok()?;
    let is_plain = !address.contains('#') && url.username().is_empty() && url.password().is_none();
    (is_plain && (url.scheme() == "https" || is_this_computer(&url))).then_some(url)
}

impl Client {
    /// The address to answer to, when it is one the app gave before, letter by letter. An app on the person's own
    /// computer listens on whatever port is free, so there the port may be another one.
    pub(super) fn may_be_answered_at(&self, address: &str) -> bool {
        let Some(url) = can_redirect_to(address) else {
            return false;
        };
        let same_but_port = |known: &String| {
            let Ok(mut known) = Url::parse(known) else { return false };
            is_this_computer(&known) && known.set_port(url.port()).is_ok() && known == url
        };
        self.redirect_uris.iter().any(|known| known == address)
            || (is_this_computer(&url) && self.redirect_uris.iter().any(same_but_port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    const ID: &str = "https://app.example.com/client.json";
    const CALLBACK: &str = "https://app.example.com/callback";

    async fn reads(id: &str, document: Value) -> Result<Client, String> {
        published(id, async |_| Ok(document))
            .await
            .map_err(|error| match error {
                Error::Refused(refusal) => refusal.code,
                other => panic!("{other}"),
            })
    }

    fn with(changes: Value) -> Value {
        let mut document = json!({ "client_id": ID, "client_name": "Published App", "redirect_uris": [CALLBACK] });
        let (Value::Object(document_fields), Value::Object(changes)) = (&mut document, changes) else {
            unreachable!("both are objects")
        };
        document_fields.extend(changes);
        document
    }

    #[tokio::test]
    async fn an_app_can_name_itself_with_a_document_it_publishes() {
        let app = Client {
            id: ID.into(),
            name: "Published App".into(),
            redirect_uris: vec![CALLBACK.into()],
            site: Some("app.example.com".into()),
        };
        assert_eq!(reads(ID, with(json!({}))).await, Ok(app.clone()));
        // ChatGPT likes a signed way best and knows ours too.
        let several = json!({
            "token_endpoint_auth_method": "private_key_jwt",
            "token_endpoint_auth_methods_supported": ["none", "private_key_jwt"],
        });
        assert_eq!(reads(ID, with(several)).await, Ok(app));
        let unnamed = reads(ID, with(json!({ "client_name": " \u{202e} " }))).await;
        assert_eq!(unnamed.unwrap().name, "app.example.com");
        for wrong in [
            with(json!({ "client_id": "https://app.example.com/other.json" })),
            with(json!({ "redirect_uris": null })),
            with(json!({ "redirect_uris": [] })),
            with(json!({ "client_name": null })),
            with(json!({ "token_endpoint_auth_method": "private_key_jwt" })),
            json!("a string"),
            Value::Null,
        ] {
            assert_eq!(reads(ID, wrong).await, Err("invalid_client".into()));
        }
    }

    #[tokio::test]
    async fn no_document_is_read_at_an_address_that_is_not_one() {
        for id in ["https://10.0.0.1/client.json", "http://app.example.com/client.json"] {
            let read = published(id, async |_| panic!("nobody is asked")).await;
            assert!(
                matches!(read, Err(Error::Refused(refusal)) if refusal.code == "invalid_client"),
                "{id}"
            );
        }
    }

    #[tokio::test]
    async fn a_document_that_does_not_arrive_is_in_the_log_by_its_site() {
        let read = published(ID, async |_| Err(NotRead::TooLarge)).await;
        assert!(matches!(read, Err(Error::Refused(refusal)) if refusal.code == "invalid_client"));
        let [line] = &store::testing::heard()[..] else {
            panic!("one line")
        };
        assert_eq!(line["event"], "client_document_not_read");
        assert_eq!(
            (&line["host"], &line["error"]),
            (&json!("app.example.com"), &json!("document_too_large"))
        );
    }
}
