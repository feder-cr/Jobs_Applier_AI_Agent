//! The way in, over the addresses.

use contract::PersonApi;
use serde_json::json;

use super::{App, CALLBACK, line_of, refreshes, register, send};
use crate::testing::TestServer;

const SITE: &str = "https://aihawk.example.com";

#[tokio::test]
async fn an_app_registers_is_let_in_uses_the_tools_and_comes_back_with_a_refresh_token() {
    let test = TestServer::new().await;
    let jane = test.ready("jane.doe@example.com").await;
    let mut app = App::new(&test, &jane).await;
    let begins = json!({
        "protocolVersion": "2025-11-25",
        "capabilities": {},
        "clientInfo": { "name": "test", "version": "1" },
    });
    let begun = app.asks("initialize", begins).await;
    let instructions = begun["instructions"].as_str().unwrap();
    assert!(instructions.contains("No tool here sends an application"));

    test.run("UPDATE oauth_tokens SET expires_at = now() WHERE kind = 'access'")
        .await;
    assert_eq!(app.sends("{}").await.status, 401);
    app.gets_tokens(refreshes(&app.client_id, &app.tokens)).await;
    let profile = app.gives("get_profile", json!({})).await;
    assert_eq!(profile["details"]["firstName"], "Jane");

    let line = line_of(&jane, "Test Agent (MCP)").await;
    jane.api.revoke_key(&line).await.unwrap();
    let ended = app.sends("{}").await;
    assert_eq!(ended.status, 401);
    assert!(ended.header("www-authenticate").contains("This sign-in has ended."));
}

#[tokio::test]
async fn without_a_key_for_the_tools_there_is_a_401_that_says_where_to_sign_in() {
    let test = TestServer::new().await;
    let jane = test.signed_in("jane.doe@example.com").await;
    // The key of a person opens the site and not the tools.
    let of_a_person = format!("Bearer {}", jane.api_key.secret());
    let place = format!(r#"resource_metadata="{SITE}/.well-known/oauth-protected-resource/mcp""#);
    for headers in [
        &[][..],
        &[("authorization", "Bearer made-up")],
        &[("authorization", &*of_a_person)],
    ] {
        for method in ["POST", "GET", "DELETE"] {
            let heard = send(&test.server, method, "/mcp", headers, "").await;
            assert_eq!(heard.status, 401);
            assert!(heard.header("www-authenticate").contains(&place));
            assert!(
                heard
                    .header("access-control-expose-headers")
                    .contains("WWW-Authenticate")
            );
        }
    }
    let app = App::new(&test, &jane).await;
    let token = format!("Bearer {}", app.tokens["access_token"].as_str().unwrap());
    let reads = send(&test.server, "GET", "/mcp", &[("authorization", &token)], "").await;
    assert_eq!((reads.status, reads.header("allow")), (405, "POST, OPTIONS"));
}

#[tokio::test]
async fn an_app_on_a_site_of_its_own_may_ask_and_nothing_with_a_secret_is_kept_on_the_way() {
    let test = TestServer::new().await;
    for path in super::super::ADDRESSES {
        let first = send(&test.server, "OPTIONS", path, &[], "").await;
        assert_eq!((first.status, &*first.body), (204, ""), "{path}");
        assert_eq!(first.header("access-control-allow-origin"), "*");
        assert!(first.header("access-control-allow-headers").contains("Authorization"));
        let reads = send(&test.server, "GET", path, &[], "").await;
        if path.starts_with("/.well-known") {
            assert_eq!(reads.status, 200);
            assert_eq!(reads.header("cache-control"), "public, max-age=3600");
        } else {
            assert_ne!(reads.status, 200);
        }
    }
    let app = App::new(&test, &test.signed_in("jane.doe@example.com").await).await;
    let form = refreshes(&app.client_id, &app.tokens);
    let granted = send(&test.server, "POST", "/oauth/token", &[], form).await;
    assert_eq!((granted.status, granted.header("cache-control")), (200, "no-store"));
    assert_eq!(app.sends("{}").await.header("cache-control"), "no-store");
}

#[tokio::test]
async fn what_is_too_long_or_not_json_is_not_registered() {
    let test = TestServer::new().await;
    let says = async |body: String| {
        let heard = send(&test.server, "POST", "/oauth/register", &[], body).await;
        (heard.status, heard.json()["error"].as_str().unwrap().to_owned())
    };
    assert_eq!(says("not json".into()).await, (400, "invalid_client_metadata".into()));
    assert_eq!(says("x".repeat(20_000)).await, (413, "invalid_request".into()));
    let app = json!({ "redirect_uris": [CALLBACK] });
    assert_eq!(register(&test.server, app).await.status, 201);
}

#[tokio::test]
async fn a_database_that_is_away_is_our_trouble_and_the_app_hears_no_more_than_that() {
    let test = TestServer::new().await;
    let app = App::new(&test, &test.signed_in("jane.doe@example.com").await).await;
    test.run("ALTER TABLE oauth_tokens RENAME TO elsewhere").await;
    let _ = store::testing::heard();
    let heard = app.sends("{}").await;
    assert_eq!(heard.status, 503);
    assert_eq!(
        heard.json(),
        json!({
            "error": "temporarily_unavailable",
            "error_description": "AIHawk cannot do this right now. Try again in a minute.",
        })
    );
    let [line] = &store::testing::heard()[..] else {
        panic!("one line")
    };
    assert_eq!(
        (&line["event"], &line["path"]),
        (&json!("request_failed"), &json!("/mcp"))
    );
}
