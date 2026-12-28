//! Letting an app in, from the consent request to the token it comes with, and back out.

use std::time::Duration;

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use contract::{ApiKey, PersonApi, PublicApi};
use serde_json::{Value, json};
use store::seal::hash_secret;
use url::Url;
use url::form_urlencoded::Serializer;

use super::tokens::Tokens;
use super::*;
use crate::Server;
use crate::people::Person;
use crate::testing::{SignedIn, TestServer};

const SITE: &str = "https://aihawk.example.com";
const CALLBACK: &str = "https://app.example.com/callback";
const VERIFIER: &str = "a-verifier-of-at-least-forty-three-characters-x";

/// What an app says, by name. `None` leaves out what it would say otherwise.
type Changes<'a> = &'a [(&'a str, Option<&'a str>)];

/// Jane, and an app that registered and wants to be let in.
struct Agents {
    test: TestServer,
    jane: SignedIn,
    client_id: String,
}

impl Agents {
    async fn new() -> Self {
        let test = TestServer::new().await;
        let app = json!({ "client_name": "Some App", "redirect_uris": [CALLBACK] });
        let client_id = registered(&test.server, app);
        let jane = test.signed_in("jane.doe@example.com").await;
        Self { test, jane, client_id }
    }

    fn server(&self) -> &Server {
        &self.test.server
    }

    fn query(&self, changes: Changes<'_>) -> String {
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(hash_secret(VERIFIER));
        written(
            &[
                ("response_type", "code"),
                ("client_id", &self.client_id),
                ("redirect_uri", CALLBACK),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("state", "its state"),
                ("resource", &format!("{SITE}/mcp")),
                ("scope", "jobs:prepare offline_access"),
            ],
            changes,
        )
    }

    async fn asks(&self, changes: Changes<'_>) -> Asked {
        match read_request(self.server(), &self.query(changes)).await {
            Ok(Request::Asked(asked)) => asked,
            other => panic!("{other:?}"),
        }
    }

    /// Why the person hears that something is wrong, by its code.
    async fn stopped(&self, query: &str) -> String {
        match read_request(self.server(), query).await {
            Err(Error::Refused(refusal)) => refusal.code,
            other => panic!("{query}: {other:?}"),
        }
    }

    async fn code(&self) -> String {
        let asked = self.asks(&[]).await;
        let to = let_in(self.server(), self.jane.person.id, &asked).await.unwrap();
        said(&to, "code").unwrap()
    }

    async fn redeem(&self, code: &str, changes: Changes<'_>) -> Result<Tokens, String> {
        let fields = [
            ("grant_type", "authorization_code"),
            ("client_id", &self.client_id),
            ("redirect_uri", CALLBACK),
            ("code_verifier", VERIFIER),
            ("resource", &format!("{SITE}/mcp")),
            ("code", code),
        ];
        self.token(&written(&fields, changes)).await
    }

    async fn refresh(&self, token: &str, changes: Changes<'_>) -> Result<Tokens, String> {
        let fields = [
            ("grant_type", "refresh_token"),
            ("client_id", &self.client_id),
            ("refresh_token", token),
        ];
        self.token(&written(&fields, changes)).await
    }

    /// The tokens, or the code of the refusal.
    async fn token(&self, form: &str) -> Result<Tokens, String> {
        exchange(self.server(), form).await.map_err(code_of)
    }

    async fn let_in(&self) -> Tokens {
        self.redeem(&self.code().await, &[]).await.unwrap()
    }

    async fn behind(&self, tokens: &Tokens) -> Option<Person> {
        find_agent(self.server(), &tokens.access_token).await.unwrap()
    }
}

fn written(fields: &[(&str, &str)], changes: Changes<'_>) -> String {
    let mut query = Serializer::new(String::new());
    for (name, value) in fields {
        let change = changes.iter().find(|(changed, _)| changed == name);
        if let Some(value) = change.map_or(Some(*value), |(_, value)| *value) {
            query.append_pair(name, value);
        }
    }
    query.finish()
}

fn code_of(error: OAuthError) -> String {
    match error {
        OAuthError::Refused { code, .. } => code.into(),
        OAuthError::Other(error) => panic!("{error}"),
    }
}

fn registered(server: &Server, app: Value) -> String {
    let taken = register(server, &app).unwrap();
    taken["client_id"].as_str().unwrap().into()
}

/// What an address says to the app that is opened with it.
fn said(address: &str, name: &str) -> Option<String> {
    let address = Url::parse(address).unwrap();
    let pair = address.query_pairs().find(|(known, _)| known == name)?;
    Some(pair.1.into_owned())
}

#[tokio::test]
async fn the_metadata_says_what_claude_chatgpt_and_codex_look_for() {
    let test = TestServer::with(|settings| settings.site_url = format!("{SITE}/").parse().unwrap()).await;
    let resource = protected_resource(&test.server);
    assert_eq!(resource["resource"], format!("{SITE}/mcp"));
    assert_eq!(resource["authorization_servers"], json!([SITE]));
    let server = authorization_server(&test.server);
    let expected = json!({
        "issuer": SITE,
        "authorization_endpoint": format!("{SITE}/oauth/authorize"),
        "token_endpoint": format!("{SITE}/oauth/token"),
        "registration_endpoint": format!("{SITE}/oauth/register"),
        "scopes_supported": ["jobs:prepare", "offline_access"],
        "token_endpoint_auth_methods_supported": ["none"],
        "code_challenge_methods_supported": ["S256"],
        "client_id_metadata_document_supported": true,
        "authorization_response_iss_parameter_supported": true,
    });
    for (name, value) in expected.as_object().unwrap() {
        assert_eq!(&server[name], value, "{name}");
    }
}

#[tokio::test]
async fn a_yes_gives_a_code_and_the_code_a_token_for_the_tools_and_nothing_else() {
    let agents = Agents::new().await;
    let asked = agents.asks(&[]).await;
    let to = let_in(agents.server(), agents.jane.person.id, &asked).await.unwrap();
    let code = said(&to, "code").unwrap();
    assert_eq!(
        to,
        format!("{CALLBACK}?code={code}&state=its+state&iss=https%3A%2F%2Faihawk.example.com")
    );

    let granted = agents.redeem(&code, &[]).await.unwrap();
    assert_eq!((granted.token_type, granted.expires_in), ("Bearer", 3600));
    assert_eq!(granted.scope, "jobs:prepare offline_access");
    let behind = agents.behind(&granted).await.unwrap();
    assert_eq!(
        (behind.id, &behind.email),
        (agents.jane.person.id, &agents.jane.person.email)
    );
    let as_key = agents.server().signed_in(&ApiKey::new(&granted.access_token)).await;
    assert!(as_key.unwrap().is_none());

    let keys = agents.jane.api.keys().await.unwrap();
    let line = keys.iter().find(|key| key.device == "Some App (MCP)").unwrap();
    assert_eq!(line.key_id, behind.key_id);
    agents.jane.api.revoke_key(&line.key_id).await.unwrap();
    assert_eq!(agents.behind(&granted).await, None);
    let refreshed = agents.refresh(&granted.refresh_token, &[]).await;
    assert_eq!(refreshed.err(), Some("invalid_grant".into()));
}

#[tokio::test]
async fn nothing_that_opens_a_door_is_stored_as_it_is() {
    let agents = Agents::new().await;
    let code = agents.code().await;
    let codes: String = agents.test.one("SELECT oauth_codes::text FROM oauth_codes").await;
    assert!(!codes.contains(&code) && codes.contains("Some App"), "{codes}");
    let tokens = agents.redeem(&code, &[]).await.unwrap();
    let kept = "SELECT string_agg(k::text || t::text, '') FROM device_keys k, oauth_tokens t";
    let kept: String = agents.test.one(kept).await;
    assert!(kept.contains("Some App (MCP)"));
    assert!(!kept.contains(&tokens.access_token) && !kept.contains(&tokens.refresh_token));
}

#[tokio::test]
async fn a_no_tells_the_app_so_and_nothing_is_made() {
    let agents = Agents::new().await;
    let to = turn_away(agents.server(), &agents.asks(&[]).await);
    let said_all = "error=access_denied&error_description=The+person+said+no.&state=its+state";
    assert_eq!(
        to,
        format!("{CALLBACK}?{said_all}&iss=https%3A%2F%2Faihawk.example.com")
    );
    assert_eq!(agents.test.one::<i64>("SELECT count(*) FROM oauth_codes").await, 0);
}

#[tokio::test]
async fn an_address_the_app_did_not_give_before_is_never_answered_to() {
    let agents = Agents::new().await;
    for wrong in [
        "https://evil.example.com/callback",
        "https://app.example.com/callback/",
        "https://app.example.com/callback?more=1",
        "http://app.example.com/callback",
        "https://app.example.com:8443/callback",
        "http://localhost/callback",
        "javascript:alert(1)",
    ] {
        let query = agents.query(&[("redirect_uri", Some(wrong))]);
        assert_eq!(agents.stopped(&query).await, "invalid_redirect_uri", "{wrong}");
    }
    let nowhere = agents.query(&[("redirect_uri", None)]);
    assert_eq!(agents.stopped(&nowhere).await, "invalid_request");
    let unknown = agents.query(&[("client_id", Some("made-up"))]);
    assert_eq!(agents.stopped(&unknown).await, "invalid_client");
    let twice = agents.query(&[]) + "&redirect_uri=" + CALLBACK;
    assert_eq!(agents.stopped(&twice).await, "invalid_request");
    let long = agents.query(&[("state", Some(&"x".repeat(4000)))]);
    assert_eq!(agents.stopped(&long).await, "invalid_request");
}

#[tokio::test]
async fn what_else_is_wrong_with_a_request_is_told_to_the_app() {
    let agents = Agents::new().await;
    for (name, value, error) in [
        ("response_type", Some("token"), "unsupported_response_type"),
        ("code_challenge", None, "invalid_request"),
        ("code_challenge", Some("too short"), "invalid_request"),
        ("code_challenge_method", Some("plain"), "invalid_request"),
        ("code_challenge_method", None, "invalid_request"),
        ("resource", Some("https://other.example.com/mcp"), "invalid_target"),
    ] {
        let query = agents.query(&[(name, value)]);
        let Request::Wrong(to) = read_request(agents.server(), &query).await.unwrap() else {
            panic!("{name} is wrong")
        };
        assert!(to.starts_with(&format!("{CALLBACK}?error={error}&")), "{to}");
        assert_eq!(said(&to, "iss").as_deref(), Some(SITE));
        assert_eq!(said(&to, "state").as_deref(), Some("its state"));
    }
    let asked = agents.asks(&[("resource", None), ("state", None)]).await;
    assert_eq!(asked.state, None);
}

#[tokio::test]
async fn an_answer_goes_behind_what_the_address_says_already_and_in_place_of_what_it_would_fake() {
    let agents = Agents::new().await;
    let callback = "https://app.example.com/callback?iss=https%3A%2F%2Fevil.example.com&of=AIHawk";
    let client_id = registered(agents.server(), json!({ "redirect_uris": [callback] }));
    let changes = [
        ("client_id", Some(client_id.as_str())),
        ("redirect_uri", Some(callback)),
        ("state", None),
    ];
    let to = turn_away(agents.server(), &agents.asks(&changes).await);
    let said_all = "of=AIHawk&error=access_denied&error_description=The+person+said+no.";
    assert_eq!(
        to,
        format!("{CALLBACK}?{said_all}&iss=https%3A%2F%2Faihawk.example.com")
    );
}

#[tokio::test]
async fn on_the_persons_own_computer_the_port_may_be_another_one_and_nothing_else_may() {
    let agents = Agents::new().await;
    let redirect_uris = ["http://localhost/callback", "http://127.0.0.1:1/callback"];
    let client_id = registered(agents.server(), json!({ "redirect_uris": redirect_uris }));
    let at = |address| [("client_id", Some(client_id.as_str())), ("redirect_uri", Some(address))];
    for good in ["http://localhost:3118/callback", "http://127.0.0.1:50123/callback"] {
        let asked = agents.asks(&at(good)).await;
        assert_eq!(asked.redirect_uri, good);
        assert_eq!(asked.client.name, "An app");
    }
    for bad in [
        "http://localhost:3118/other",
        "http://localhost.example.com:3118/callback",
        "https://localhost/callback",
    ] {
        let query = agents.query(&at(bad));
        assert_eq!(agents.stopped(&query).await, "invalid_redirect_uri", "{bad}");
    }
    assert!(is_this_computer(&"http://[::1]:3000/".parse().unwrap()));
    assert!(!is_this_computer(&CALLBACK.parse().unwrap()));
}

#[tokio::test]
async fn registration_keeps_the_addresses_it_can_answer_to_and_refuses_when_there_are_none() {
    let test = TestServer::new().await;
    let app = json!({ "client_name": "  An\u{202e}editor ", "redirect_uris": ["editor://callback", CALLBACK] });
    let taken = register(&test.server, &app).unwrap();
    assert_eq!(taken["client_name"], "Aneditor");
    assert_eq!(taken["redirect_uris"], json!([CALLBACK]));
    assert_eq!(taken["token_endpoint_auth_method"], "none");
    let refused = |app: Value| register(&test.server, &app).map_err(code_of).unwrap_err();
    for none in [
        json!(["javascript:alert(1)"]),
        json!(["http://app.example.com/"]),
        json!([format!("{CALLBACK}#x")]),
        json!(["https://jane@app.example.com/callback"]),
        json!([format!("{CALLBACK}/{}", "x".repeat(500))]),
        json!([CALLBACK, 1]),
        json!(vec![CALLBACK; 21]),
        json!([]),
        Value::Null,
    ] {
        let app = json!({ "client_name": "An app", "redirect_uris": &none });
        assert_eq!(refused(app), "invalid_redirect_uri", "{none}");
    }
    assert_eq!(refused(json!({})), "invalid_redirect_uri");
    for broken in [
        json!({ "client_name": null, "redirect_uris": [CALLBACK] }),
        json!(["An app", [CALLBACK]]),
        json!("An app"),
        json!({ "redirect_uris": vec![format!("{CALLBACK}/{}", "x".repeat(400)); 4] }),
    ] {
        assert_eq!(refused(broken.clone()), "invalid_client_metadata", "{broken}");
    }
}

#[tokio::test]
async fn a_code_works_once_within_a_minute_for_the_app_and_the_address_it_was_made_for() {
    let agents = Agents::new().await;
    let not_valid = Some("invalid_grant".to_owned());
    let code = agents.code().await;
    assert!(agents.redeem(&code, &[]).await.is_ok());
    assert_eq!(agents.redeem(&code, &[]).await.err(), not_valid);

    let late = agents.code().await;
    agents
        .test
        .run("UPDATE oauth_codes SET expires_at = expires_at - interval '61 seconds'")
        .await;
    assert_eq!(agents.redeem(&late, &[]).await.err(), not_valid);

    let other = json!({ "client_name": "Another", "redirect_uris": [CALLBACK] });
    let other = registered(agents.server(), other);
    for wrong in [
        ("client_id", other.as_str()),
        ("redirect_uri", "https://app.example.com/other"),
        ("code_verifier", "not-the-verifier-that-was-promised-at-the-start"),
        ("code_verifier", ""),
    ] {
        let once = agents.code().await;
        let changes = [(wrong.0, Some(wrong.1))];
        assert_eq!(agents.redeem(&once, &changes).await.err(), not_valid, "{wrong:?}");
        // The wrong try used it up.
        assert_eq!(agents.redeem(&once, &[]).await.err(), not_valid);
    }
    let without_address = agents.redeem(&agents.code().await, &[("redirect_uri", None)]).await;
    assert!(without_address.is_ok());

    let elsewhere = [("resource", Some("https://other.example.com"))];
    let elsewhere = agents.redeem(&agents.code().await, &elsewhere).await;
    assert_eq!(elsewhere.err(), Some("invalid_target".into()));
    assert_eq!(agents.redeem("made-up", &[]).await.err(), not_valid);
    let id = &agents.client_id;
    for (form, error) in [
        (
            format!("grant_type=client_credentials&client_id={id}"),
            "unsupported_grant_type",
        ),
        (format!("client_id={id}"), "unsupported_grant_type"),
        ("grant_type=authorization_code".into(), "invalid_request"),
        (format!("client_id={id}&client_id={id}"), "invalid_request"),
    ] {
        assert_eq!(agents.token(&form).await.err(), Some(error.into()), "{form}");
    }
}

#[tokio::test]
async fn a_token_ends_after_an_hour_and_a_refresh_token_brings_the_next_one() {
    let agents = Agents::new().await;
    let first = agents.let_in().await;
    let key = agents.behind(&first).await.unwrap().key_id;
    agents
        .test
        .run("UPDATE oauth_tokens SET expires_at = now() WHERE kind = 'access'")
        .await;
    assert_eq!(agents.behind(&first).await, None);

    let second = agents.refresh(&first.refresh_token, &[]).await.unwrap();
    assert_ne!(second.refresh_token, first.refresh_token);
    // Still the same line on the account page.
    assert_eq!(agents.behind(&second).await.unwrap().key_id, key);

    // The app asked twice at once, or the answer got lost on the way. Whichever it keeps has to work.
    let again = agents.refresh(&first.refresh_token, &[]).await.unwrap();
    assert!(agents.behind(&second).await.is_some());
    assert!(agents.behind(&again).await.is_some());
    assert_eq!(find_agent(agents.server(), &again.refresh_token).await.unwrap(), None);

    let another = [("client_id", Some("another"))];
    let of_another = agents.refresh(&again.refresh_token, &another).await;
    assert_eq!(of_another.err(), Some("invalid_grant".into()));
    assert_eq!(agents.refresh("made-up", &[]).await.err(), Some("invalid_grant".into()));
    let as_refresh = agents.refresh(&again.access_token, &[]).await;
    assert_eq!(as_refresh.err(), Some("invalid_grant".into()));
}

#[tokio::test]
async fn a_refresh_token_used_a_second_time_later_signs_the_app_out() {
    let agents = Agents::new().await;
    let first = agents.let_in().await;
    let second = agents.refresh(&first.refresh_token, &[]).await.unwrap();
    agents
        .test
        .run("UPDATE oauth_tokens SET used_at = used_at - interval '61 seconds'")
        .await;
    let ended = Some("invalid_grant".to_owned());
    assert_eq!(agents.refresh(&first.refresh_token, &[]).await.err(), ended);
    assert_eq!(agents.behind(&second).await, None);
    assert_eq!(agents.refresh(&second.refresh_token, &[]).await.err(), ended);
    let events: Vec<_> = store::testing::heard()
        .iter()
        .map(|line| line["event"].clone())
        .collect();
    assert_eq!(events, ["refresh_token_used_twice"]);
}

#[tokio::test]
async fn an_app_that_comes_back_while_it_is_being_signed_out_hears_that_it_is_over() {
    let agents = Agents::new().await;
    let tokens = agents.let_in().await;
    // What deleting a key does, taken apart: first the key is locked, then its tokens go.
    let mut tx = agents.server().db.begin().await.unwrap();
    let lock = "SELECT 1 FROM device_keys WHERE scope = 'agent' FOR UPDATE";
    sqlx::query(lock).execute(&mut tx).await.unwrap();
    let sign_out = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let gone = "DELETE FROM device_keys WHERE scope = 'agent'";
        sqlx::query(gone).execute(&mut tx).await.unwrap();
        tx.commit().await.unwrap();
    };
    let (refreshed, ()) = tokio::join!(agents.refresh(&tokens.refresh_token, &[]), sign_out);
    assert_eq!(refreshed.err(), Some("invalid_grant".into()));
}

#[tokio::test]
async fn the_schedule_clears_away_what_is_over_and_keeps_what_is_not() {
    let agents = Agents::new().await;
    let over = agents.let_in().await;
    let key = agents.behind(&over).await.unwrap().key_id;
    agents.code().await;
    agents
        .test
        .run(
            "UPDATE oauth_tokens SET expires_at = now() - interval '1 second';
             UPDATE oauth_codes SET expires_at = now() - interval '1 second'",
        )
        .await;
    let alive = agents.let_in().await;
    // The code of a minute ago is over, and the one that was used is gone already.
    let waiting = agents.code().await;
    sweep_agents(agents.server()).await.unwrap();
    assert_eq!(agents.test.one::<i64>("SELECT count(*) FROM oauth_codes").await, 1);
    let keys = agents.jane.api.keys().await.unwrap();
    assert!(keys.iter().all(|line| line.key_id != key));
    // Jane's own key has no token of an app, and stays.
    assert_eq!(keys.len(), 2);
    assert!(agents.behind(&alive).await.is_some());
    assert!(agents.redeem(&waiting, &[]).await.is_ok());
}
