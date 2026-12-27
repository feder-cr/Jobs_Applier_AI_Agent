//! An app as the server meets it, from finding out how to be let in to the last of its tools: in requests alone.

mod both_versions;
mod door;
mod recorded;
mod tools;

use contract::PersonApi;
use http::HeaderMap;
use serde_json::{Value, json};
use url::Url;
use url::form_urlencoded::Serializer;

use super::{Request, answer, let_in, read_request};
use crate::Server;
use crate::testing::{SignedIn, TestServer};

const CALLBACK: &str = "https://app.example.com/callback";
/// The code verifier that the standard has for an example, and the challenge made of it.
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

/// What the server says to an app.
#[derive(Debug)]
struct Heard {
    status: u16,
    headers: HeaderMap,
    body: String,
}

impl Heard {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }

    fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", |value| value.to_str().unwrap())
    }
}

async fn send(server: &Server, method: &str, path: &str, headers: &[(&str, &str)], body: impl Into<Vec<u8>>) -> Heard {
    let request = http::Request::builder().method(method).uri(path);
    let request = headers
        .iter()
        .fold(request, |request, (name, value)| request.header(*name, *value));
    let (head, body) = answer(server, request.body(body.into()).unwrap()).await.into_parts();
    Heard {
        status: head.status.as_u16(),
        headers: head.headers,
        body: String::from_utf8(body).unwrap(),
    }
}

async fn register(server: &Server, app: Value) -> Heard {
    send(server, "POST", "/oauth/register", &[], app.to_string()).await
}

/// What the app opens in the browser: the question whether it may come in.
fn asks(client_id: &str) -> String {
    asks_at(client_id, CALLBACK)
}

fn asks_at(client_id: &str, address: &str) -> String {
    let fields = [
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", address),
        ("code_challenge", CHALLENGE),
        ("code_challenge_method", "S256"),
        ("state", "its state"),
        ("scope", "jobs:prepare offline_access"),
    ];
    Serializer::new(String::new()).extend_pairs(fields).finish()
}

/// The person reads what the app asks, and says yes. This is where the browser goes with the answer.
async fn allow(server: &Server, someone: &SignedIn, query: &str) -> String {
    let Request::Asked(asked) = read_request(server, query).await.unwrap() else {
        panic!("this can be asked")
    };
    let_in(server, someone.person.id, &asked).await.unwrap()
}

fn code_in(address: &str) -> String {
    let address: Url = address.parse().unwrap();
    let code = address.query_pairs().find(|(name, _)| name == "code");
    code.unwrap().1.into_owned()
}

fn redeems(client_id: &str, code: &str) -> String {
    let fields = [
        ("grant_type", "authorization_code"),
        ("client_id", client_id),
        ("redirect_uri", CALLBACK),
        ("code_verifier", VERIFIER),
        ("code", code),
    ];
    Serializer::new(String::new()).extend_pairs(fields).finish()
}

fn refreshes(client_id: &str, tokens: &Value) -> String {
    let fields = [
        ("grant_type", "refresh_token"),
        ("client_id", client_id),
        ("refresh_token", tokens["refresh_token"].as_str().unwrap()),
    ];
    Serializer::new(String::new()).extend_pairs(fields).finish()
}

/// An app that somebody let in.
struct App {
    server: Server,
    client_id: String,
    tokens: Value,
}

/// What a tool says, and gives.
type Given = (String, Value);

impl App {
    async fn new(test: &TestServer, someone: &SignedIn) -> Self {
        let server = test.server.clone();
        let app = json!({ "client_name": "Test Agent", "redirect_uris": [CALLBACK] });
        let registered = register(&server, app).await;
        assert_eq!(registered.status, 201);
        let client_id = registered.json()["client_id"].as_str().unwrap().to_owned();
        let code = code_in(&allow(&server, someone, &asks(&client_id)).await);
        let mut app = Self {
            server,
            tokens: Value::Null,
            client_id,
        };
        app.gets_tokens(redeems(&app.client_id, &code)).await;
        app
    }

    async fn gets_tokens(&mut self, form: String) {
        let granted = send(&self.server, "POST", "/oauth/token", &[], form).await;
        assert_eq!(granted.status, 200, "{}", granted.body);
        self.tokens = granted.json();
    }

    async fn sends(&self, body: impl Into<Vec<u8>>) -> Heard {
        let token = format!("Bearer {}", self.tokens["access_token"].as_str().unwrap());
        let headers = [
            ("authorization", &*token),
            ("accept", "application/json, text/event-stream"),
            ("content-type", "application/json"),
        ];
        send(&self.server, "POST", "/mcp", &headers, body).await
    }

    async fn asks(&self, method: &str, params: Value) -> Value {
        let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let heard = self.sends(message.to_string()).await;
        assert_eq!(heard.status, 200, "{}", heard.body);
        heard.json()["result"].take()
    }

    /// Calls a tool and checks that an app which shows its model only the text shows it everything.
    async fn calls(&self, tool: &str, input: Value) -> Result<Given, String> {
        let mut result = self
            .asks("tools/call", json!({ "name": tool, "arguments": input }))
            .await;
        let text = |at: usize| result["content"][at]["text"].as_str().map(str::to_owned);
        let says = text(0).unwrap();
        if result["isError"] == true {
            return Err(says);
        }
        assert_eq!(text(1).unwrap(), result["structuredContent"].to_string());
        Ok((says, result["structuredContent"].take()))
    }

    async fn gives(&self, tool: &str, input: Value) -> Value {
        self.calls(tool, input).await.unwrap().1
    }

    async fn refused(&self, tool: &str, input: Value) -> String {
        self.calls(tool, input).await.unwrap_err()
    }
}

/// The app's line on the page of the account.
async fn line_of(someone: &SignedIn, device: &str) -> contract::KeyId {
    let lines = someone.api.keys().await.unwrap();
    let line = lines.into_iter().find(|line| line.device == device);
    line.unwrap().key_id
}
