//! What apps have sent, with the answers they got before the site was in Rust, word for word: the session of the protocol's
//! own client, every version of the protocol, what each tool says to input it does not take, and all else that can be
//! wrong with a request.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use super::{App, Heard, send};
use crate::testing::TestServer;

/// What a request to the tools says about itself, when a record does not say otherwise.
const USUAL: [(&str, &str); 4] = [
    ("authorization", "Bearer <token>"),
    ("accept", "application/json, text/event-stream"),
    ("content-type", "application/json"),
    ("mcp-protocol-version", "2025-11-25"),
];
const HEADERS_THAT_COUNT: [&str; 5] = [
    "content-type",
    "cache-control",
    "www-authenticate",
    "allow",
    "retry-after",
];

#[derive(Debug, Deserialize)]
struct Exchange {
    method: String,
    path: String,
    /// None for one of the usual that is not there.
    #[serde(default)]
    headers: BTreeMap<String, Option<String>>,
    #[serde(default)]
    body: String,
    /// With so many blanks behind it that it is this long.
    #[serde(default)]
    padded_to: Option<usize>,
    answer: Answer,
}

#[derive(Debug, Deserialize)]
struct Answer {
    status: u16,
    headers: BTreeMap<String, String>,
    body: Value,
}

impl Exchange {
    fn body(&self) -> String {
        let missing = self.padded_to.unwrap_or(0).saturating_sub(self.body.len());
        self.body.clone() + &" ".repeat(missing)
    }

    /// The headers, with the token of whoever sends it now.
    fn headers(&self, token: &str) -> Vec<(&str, String)> {
        let usual = USUAL
            .iter()
            .filter(|(name, _)| self.path == "/mcp" && !self.headers.contains_key(*name));
        let others = self
            .headers
            .iter()
            .filter_map(|(name, value)| Some((name.as_str(), value.as_deref()?)));
        usual
            .copied()
            .chain(others)
            .map(|(name, value)| (name, value.replace("<token>", token)))
            .collect()
    }
}

impl Answer {
    fn of(heard: &Heard) -> Self {
        let headers = HEADERS_THAT_COUNT
            .iter()
            .filter(|name| heard.headers.contains_key(**name))
            .map(|name| ((*name).to_owned(), heard.header(name).to_owned()));
        let body = if heard.body.is_empty() {
            Value::Null
        } else {
            heard.json()
        };
        // So that a record of the value is one of every byte.
        let written = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        assert_eq!(written, heard.body);
        Self {
            status: heard.status,
            headers: headers.collect(),
            body,
        }
    }
}

fn recorded() -> Vec<Exchange> {
    serde_json::from_str(include_str!("recorded.json")).unwrap()
}

#[tokio::test]
async fn an_app_gets_the_answers_it_has_always_got() {
    let test = TestServer::new().await;
    let app = App::new(&test, &test.signed_in("jane.doe@example.com").await).await;
    let token = app.tokens["access_token"].as_str().unwrap();
    for exchange in recorded() {
        let headers = exchange.headers(token);
        let headers: Vec<_> = headers.iter().map(|(name, value)| (*name, value.as_str())).collect();
        let heard = send(
            &test.server,
            &exchange.method,
            &exchange.path,
            &headers,
            exchange.body(),
        )
        .await;
        let (ours, known) = (Answer::of(&heard), &exchange.answer);
        assert_eq!(
            (ours.status, &ours.headers),
            (known.status, &known.headers),
            "{exchange:#?}"
        );
        // Values may be equal and written in another order.
        assert_eq!(ours.body.to_string(), known.body.to_string(), "{}", exchange.body);
        test.run("DELETE FROM rate_limits").await;
    }
}
