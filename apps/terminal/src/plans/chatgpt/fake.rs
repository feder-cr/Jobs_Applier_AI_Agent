//! OpenAI as the tests see it: the sign-in with ChatGPT, for one invented person, and the models their plan answers with.
//! It keeps to https://developers.openai.com/siwc/token-sharing-open-source, refuses what is refused there, and keeps every
//! call. It is on this computer, and the real one is never called.

use super::{ChatGpt, OpenAi, PlanError};
use crate::home::Home;
use crate::wire::{Asked, Said, serve};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use jsonwebtoken::jwk::{Jwk, JwkSet};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use rcgen::{KeyPair, PKCS_RSA_SHA256, RsaKeySize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::thread::sleep;
use std::time::Duration;
use tempfile::TempDir;
use url::Url;

pub const TOKEN: &str = "/api/accounts/oauth/token";
pub const REVOKE: &str = "/api/accounts/oauth/revoke";
pub const DISCOVERY: &str = "/.well-known/openid-configuration";
pub const KEYS: &str = "/.well-known/jwks.json";
pub const MODELS: &str = "/v1/models";
pub const RESPONSES: &str = "/v1/responses";
pub const LIMIT: &str = "subscription_sharing_usage_limit_exceeded";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// What the documentation names as not taken on a person's plan.
const NOT_TAKEN: [&str; 16] = [
    "background",
    "conversation",
    "max_output_tokens",
    "max_tool_calls",
    "metadata",
    "moderation",
    "multi_agent",
    "previous_response_id",
    "prompt",
    "prompt_cache_retention",
    "safety_identifier",
    "temperature",
    "top_logprobs",
    "top_p",
    "truncation",
    "user",
];

fn new_key() -> EncodingKey {
    let key = KeyPair::generate_rsa_for(&PKCS_RSA_SHA256, RsaKeySize::_2048).unwrap();
    EncodingKey::from_rsa_pem(key.serialize_pem().as_bytes()).unwrap()
}

static SIGNING: LazyLock<EncodingKey> = LazyLock::new(new_key);

fn listed(key: &EncodingKey) -> Said {
    let mut key = Jwk::from_encoding_key(key, Algorithm::RS256).unwrap();
    key.common.key_id = Some("key-1".into());
    Said::json(200, &json!(JwkSet { keys: vec![key] }))
}

/// The keys of someone else, under the same name.
pub fn keys_of_someone_else() -> Said {
    listed(&new_key())
}

/// What the person says in the browser.
#[derive(Clone, Copy, PartialEq)]
pub enum Says {
    Yes,
    No,
    YesWithoutThePlan,
}

struct Code {
    asked: HashMap<String, String>,
    client: String,
    granted: String,
}

pub struct State {
    pub calls: Vec<Asked>,
    /// Who is signed in to ChatGPT in the browser.
    pub person: &'static str,
    pub says: Says,
    clients: HashSet<String>,
    codes: HashMap<String, Code>,
    /// The refresh tokens that work, each with its client, and the ones already used once.
    pub good: HashMap<String, String>,
    pub used: HashSet<String>,
    pub access: HashSet<String>,
    pub revoked: Vec<String>,
    pub models: Value,
    /// What to answer in place of the truth, by path.
    pub instead: HashMap<&'static str, VecDeque<Said>>,
    /// How long it takes to answer.
    pub takes: Duration,
    /// What the token that says who signed in says otherwise.
    pub claims: Value,
    issuer: String,
}

pub struct FakeOpenAi {
    pub issuer: String,
    state: Arc<Mutex<State>>,
}

impl FakeOpenAi {
    pub fn new() -> Self {
        let model =
            |slug: &str, visibility: &str| json!({ "slug": slug, "display_name": slug, "visibility": visibility });
        let state = Arc::new(Mutex::new(State {
            calls: Vec::new(),
            person: "jane",
            says: Says::Yes,
            clients: HashSet::new(),
            codes: HashMap::new(),
            good: HashMap::new(),
            used: HashSet::new(),
            access: HashSet::new(),
            revoked: Vec::new(),
            models: json!([
                model("gpt-large", "list"),
                model("gpt-hidden", "hide"),
                model("gpt-small", "list")
            ]),
            instead: HashMap::new(),
            takes: Duration::ZERO,
            claims: json!({}),
            issuer: String::new(),
        }));
        let kept = Arc::clone(&state);
        let issuer = serve(move |asked| {
            let mut state = kept.lock().unwrap();
            let (said, takes) = (state.hear(asked), state.takes);
            drop(state);
            sleep(takes);
            said
        });
        state.lock().unwrap().issuer.clone_from(&issuer);
        Self { issuer, state }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn account(&self, folder: &TempDir) -> ChatGpt {
        let openai = OpenAi::at(&self.issuer, &format!("{}/v1", self.issuer)).unwrap();
        ChatGpt::new(&Home::at(folder.path().into()).unwrap(), Arc::new(openai))
    }

    pub fn instead(&self, path: &'static str, said: impl IntoIterator<Item = Said>) {
        self.state().instead.insert(path, said.into_iter().collect());
    }

    fn asked(&self, path: &str) -> Vec<Asked> {
        self.state()
            .calls
            .iter()
            .filter(|call| call.path == path)
            .cloned()
            .collect()
    }

    pub fn times(&self, path: &str) -> usize {
        self.asked(path).len()
    }

    /// The kinds of proof that were given for tokens.
    pub fn grants(&self) -> Vec<String> {
        let forms = self.asked(TOKEN).into_iter().map(|call| form(&call.body));
        forms.map(|mut form| form.remove("grant_type").unwrap()).collect()
    }

    /// What the models were asked.
    pub fn requests(&self) -> Vec<Value> {
        self.asked(RESPONSES).iter().map(Asked::json).collect()
    }

    /// The whole sign-in, with a browser that does what it is sent to do. The address that was shown comes back too.
    pub async fn sign_in(&self, account: &ChatGpt, another: bool) -> (String, Result<(), PlanError>) {
        let mut shown = String::new();
        let show = |address: &str| {
            address.clone_into(&mut shown);
            let back = self.callback(address);
            std::thread::spawn(move || assert!(visit("GET", &back).contains("Go back to AIHawk.")));
            Ok(())
        };
        let signed_in = account.sign_in(show, another).await;
        (shown, signed_in)
    }

    /// Where the browser is sent back to, once the person has answered.
    pub fn callback(&self, address: &str) -> String {
        let mut state = self.state();
        let (page, asked) = parts(address);
        assert_eq!(page, format!("{}/api/accounts/authorize", self.issuer));
        let (back, _) = asked["redirect_uri"].split_once("/auth/callback").unwrap();
        assert!(back.starts_with("http://127.0.0.1:"), "{back}");
        let is_new = asked["client_id"] == "dynamic_agent_client";
        assert!(asked["ext_agent_host_id"].starts_with("urn:uuid:"));
        assert!(asked["response_type"] == "code" && asked["code_challenge_method"] == "S256");
        assert!(asked["scope"] == SCOPES && asked["resource"] == format!("{}/v1", self.issuer));
        assert_eq!(asked.contains_key("agent_name_hint"), is_new);
        assert!(
            ["state", "nonce", "code_challenge"]
                .iter()
                .all(|name| asked[*name].len() >= 43)
        );
        let mut back = Url::parse(&asked["redirect_uri"]).unwrap();
        back.query_pairs_mut().append_pair("state", &asked["state"]);
        if state.says == Says::No {
            back.query_pairs_mut().append_pair("error", "access_denied");
            return back.into();
        }
        let client = if is_new {
            format!("oaiapp_{}", state.person)
        } else {
            asked["client_id"].clone()
        };
        state.clients.insert(client.clone());
        let code = format!("code_{}", state.calls.len());
        let granted = match state.says {
            Says::Yes => SCOPES.to_owned(),
            _ => SCOPES.replace(" chatgpt.tokens.use.direct", ""),
        };
        back.query_pairs_mut()
            .append_pair("code", &code)
            .append_pair("scope", &granted);
        if is_new {
            // The client's name comes back on the first sign-in only.
            back.query_pairs_mut().append_pair("client_id", &client);
        }
        let given = Code { asked, client, granted };
        state.codes.insert(code, given);
        back.into()
    }
}

/// An address without its query, and what its query says.
pub fn parts(address: &str) -> (String, HashMap<String, String>) {
    let (page, query) = address.split_once('?').unwrap();
    (page.into(), form(query.as_bytes()))
}

fn form(body: &[u8]) -> HashMap<String, String> {
    url::form_urlencoded::parse(body).into_owned().collect()
}

/// A browser goes there, and shows this. Nothing, when nobody is there.
pub fn visit(method: &str, address: &str) -> String {
    let (host, rest) = address.strip_prefix("http://").unwrap().split_once('/').unwrap();
    let mut said = String::new();
    if let Ok(mut to) = TcpStream::connect(host) {
        write!(to, "{method} /{rest} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        to.read_to_string(&mut said).unwrap();
    }
    said
}

impl State {
    fn hear(&mut self, asked: &Asked) -> Said {
        self.calls.push(asked.clone());
        if let Some(said) = self.instead.get_mut(asked.path.as_str()).and_then(VecDeque::pop_front) {
            return said;
        }
        let bearer = asked
            .headers
            .get("authorization")
            .and_then(|key| key.strip_prefix("Bearer "));
        match asked.path.as_str() {
            KEYS => listed(&SIGNING),
            DISCOVERY => {
                let revoke = format!("{}{REVOKE}", self.issuer);
                Said::json(200, &json!({ "issuer": self.issuer, "revocation_endpoint": revoke }))
            }
            TOKEN => self.token(&form(&asked.body)),
            REVOKE => {
                let form = form(&asked.body);
                assert!(form["token_type_hint"] == "refresh_token" && self.clients.contains(&form["client_id"]));
                self.good.remove(&form["token"]);
                self.revoked.push(form["token"].clone());
                Said::text(200, "")
            }
            _ if bearer.is_none_or(|key| !self.access.contains(key)) => {
                refusal(401, "subscription_sharing_invalid_user", json!({}))
            }
            MODELS => Said::json(200, &json!({ "models": self.models })),
            RESPONSES => respond(&asked.json()),
            other => panic!("nobody asks for {other}"),
        }
    }

    fn token(&mut self, form: &HashMap<String, String>) -> Said {
        assert!(form["resource"] == format!("{}/v1", self.issuer) && !form.contains_key("client_secret"));
        let client = &form["client_id"];
        if form["grant_type"] == "authorization_code" {
            let Some(code) = self.codes.remove(&form["code"]) else {
                return Said::json(400, &json!({ "error": "invalid_grant" }));
            };
            let proof = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&form["code_verifier"]));
            assert!(proof == code.asked["code_challenge"] && form["redirect_uri"] == code.asked["redirect_uri"]);
            assert_eq!(*client, code.client);
            let mut given = self.tokens(client);
            given["scope"] = code.granted.into();
            given["id_token"] = self.who(client, &code.asked["nonce"]).into();
            return Said::json(200, &given);
        }
        assert!(form["grant_type"] == "refresh_token" && !form.contains_key("scope"));
        let given = &form["refresh_token"];
        if self.used.contains(given) {
            // Someone has a copy: OpenAI ends the sign-in for all of them.
            self.good.clear();
            return refusal(400, "refresh_token_reused", json!({}));
        }
        if self.good.remove(given).as_ref() != Some(client) {
            return Said::json(400, &json!({ "error": "invalid_grant" }));
        }
        self.used.insert(given.clone());
        Said::json(200, &self.tokens(client))
    }

    fn tokens(&mut self, client: &str) -> Value {
        let number = self.used.len() + self.good.len() + self.access.len();
        let (access, refresh) = (format!("access-secret-{number}"), format!("refresh-secret-{number}"));
        self.access.insert(access.clone());
        self.good.insert(refresh.clone(), client.into());
        json!({ "access_token": access, "refresh_token": refresh, "token_type": "Bearer", "expires_in": 3600 })
    }

    fn who(&self, client: &str, nonce: &str) -> String {
        let now = chrono::Utc::now().timestamp();
        let (subject, email) = (format!("user-{}", self.person), format!("{}@example.com", self.person));
        let mut claims = json!({
            "iss": self.issuer, "aud": client, "sub": subject, "email": email, "iat": now, "exp": now + 3600, "nonce": nonce,
        });
        claims
            .as_object_mut()
            .unwrap()
            .extend(self.claims.as_object().unwrap().clone());
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("key-1".into());
        encode(&header, &claims, &SIGNING).unwrap()
    }
}

/// Scores for every job asked about: 5, 4, 3, 2, 1 and again.
fn respond(asked: &Value) -> Said {
    let fields = asked.as_object().unwrap();
    assert!(!NOT_TAKEN.iter().any(|name| fields.contains_key(*name)) && !fields.contains_key("tools"));
    assert!(asked["store"] == false && asked["stream"] == true);
    let input = asked["input"].as_array().unwrap();
    assert!(input.len() == 1 && input[0]["role"] == "user");
    let data: Value = serde_json::from_str(input[0]["content"].as_str().unwrap()).unwrap();
    let jobs = data["jobs"].as_array().unwrap().iter().enumerate();
    let score =
        |(at, job): (usize, &Value)| json!({ "listingId": job["listingId"], "reason": "Yes.", "value": 5 - at % 5 });
    let answer = json!({ "scores": jobs.map(score).collect::<Vec<_>>() }).to_string();
    // In pieces, as a model writes it.
    let mut events: Vec<Value> = answer
        .as_bytes()
        .chunks(40)
        .map(|piece| said(str::from_utf8(piece).unwrap()))
        .collect();
    events.push(done());
    stream(&events)
}

pub fn stream(events: &[Value]) -> Said {
    let event = |event: &Value| format!("event: {}\ndata: {event}\n\n", event["type"].as_str().unwrap());
    let events: String = events.iter().map(event).collect();
    Said::text(200, events).with("content-type", "text/event-stream")
}

pub fn said(text: &str) -> Value {
    json!({ "type": "response.output_text.delta", "delta": text })
}

pub fn done() -> Value {
    json!({ "type": "response.completed", "response": { "status": "completed" } })
}

pub fn failed(code: &str) -> Value {
    let error = json!({ "code": code, "message": "in OpenAI's words" });
    json!({ "type": "response.failed", "response": { "status": "failed", "error": error } })
}

pub fn refusal(status: u16, code: &str, more: Value) -> Said {
    let mut error = json!({ "code": code, "message": "in OpenAI's words" });
    error.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    Said::json(status, &json!({ "error": error }))
}
