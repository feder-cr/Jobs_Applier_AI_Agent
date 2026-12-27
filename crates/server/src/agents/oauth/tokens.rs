//! A code becomes a token for `/mcp`, and later a refresh token becomes the next one. None is stored as it is sent.

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use serde::Serialize;
use serde_json::json;
use store::log::log;
use store::seal::{hash_secret, random_secret, same_secret};
use store::{PersonId, Tx};
use uuid::Uuid;

use super::OAuthError;
use super::authorize::Fields;
use super::metadata::{SCOPE, is_ours, mcp_url};
use crate::people::{Person, Scope, create_key};
use crate::{Result, Server};

const ACCESS_SECONDS: u32 = 60 * 60;
const REFRESH_SECONDS: u32 = 90 * 24 * 60 * 60;

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Tokens {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: u32,
    pub refresh_token: String,
    pub scope: String,
}

/// The person who let this app in, or None when the token is unknown, over or signed out.
pub async fn find_agent(server: &Server, token: &str) -> Result<Option<Person>> {
    let found: Option<(PersonId, String, Uuid)> = sqlx::query_as(
        "WITH used AS (
           UPDATE device_keys SET last_used_at = now() FROM oauth_tokens
           WHERE oauth_tokens.hash = $1 AND id = key_id AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')
         )
         SELECT people.id, people.email, device_keys.id
         FROM oauth_tokens JOIN device_keys ON device_keys.id = key_id JOIN people ON people.id = person_id
         WHERE oauth_tokens.hash = $1 AND kind = 'access' AND expires_at > now()",
    )
    .bind(hash_secret(token))
    .fetch_optional(&server.db)
    .await?;
    Ok(found.map(|(id, email, key)| Person {
        id,
        email,
        key_id: key.to_string().into(),
    }))
}

/// The answer to the form an app sends to `/oauth/token`.
pub async fn exchange(server: &Server, form: &str) -> Result<Tokens, OAuthError> {
    let form = Fields::read(form);
    let one = |name: &str| {
        let twice = |_| OAuthError::refused("invalid_request", format!("{name} came more than once."));
        form.one(name).map_err(twice)
    };
    let client = one("client_id")?.unwrap_or_default();
    if client.is_empty() {
        return Err(OAuthError::refused("invalid_request", "client_id is missing."));
    }
    if !form.all("resource").all(|resource| is_ours(server, resource)) {
        let words = format!("The only resource here is {}.", mcp_url(server));
        return Err(OAuthError::refused("invalid_target", words));
    }
    let over = |words: &str| OAuthError::refused("invalid_grant", words);
    match one("grant_type")? {
        Some("refresh_token") => refresh(server, one("refresh_token")?.unwrap_or_default(), client)
            .await?
            .ok_or_else(|| over("This sign-in has ended. Connect again.")),
        Some("authorization_code") => {
            let code = one("code")?.unwrap_or_default();
            let (redirect_uri, verifier) = (one("redirect_uri")?, one("code_verifier")?);
            redeem(server, code, client, redirect_uri, verifier.unwrap_or_default())
                .await?
                .ok_or_else(|| over("This code is not valid. It works once, within a minute."))
        }
        _ => {
            let words = "Only authorization_code and refresh_token are known.";
            Err(OAuthError::refused("unsupported_grant_type", words))
        }
    }
}

/// None when the code is not good, or not for whoever sent it.
async fn redeem(
    server: &Server,
    code: &str,
    client: &str,
    redirect_uri: Option<&str>,
    verifier: &str,
) -> Result<Option<Tokens>> {
    #[derive(sqlx::FromRow)]
    struct Promised {
        person_id: PersonId,
        client_id: String,
        client_name: String,
        redirect_uri: String,
        code_challenge: String,
        in_time: bool,
    }
    // Gone with the first try, whatever comes of it.
    let promised: Option<Promised> = sqlx::query_as(
        "DELETE FROM oauth_codes WHERE hash = $1
         RETURNING person_id, client_id, client_name, redirect_uri, code_challenge, expires_at > now() AS in_time",
    )
    .bind(hash_secret(code))
    .fetch_optional(&server.db)
    .await?;
    let is_its_own = |promised: &Promised| {
        promised.in_time
            && promised.client_id == client
            // OAuth 2.1 leaves the address out here. An app that still sends it has to send the same one.
            && redirect_uri.is_none_or(|address| address == promised.redirect_uri)
            && same_secret(&BASE64_URL_SAFE_NO_PAD.encode(hash_secret(verifier)), &promised.code_challenge)
    };
    let Some(promised) = promised.filter(is_its_own) else {
        return Ok(None);
    };
    let mut tx = server.db.begin().await?;
    let device = format!("{} (MCP)", promised.client_name);
    let key = create_key(&mut tx, promised.person_id, &device, Scope::Agent).await?;
    let tokens = issue(&mut tx, key.key_id.as_str(), client).await?;
    tx.commit().await?;
    Ok(Some(tokens))
}

/// None when the token is over, unknown, or was used before.
async fn refresh(server: &Server, token: &str, client: &str) -> Result<Option<Tokens>> {
    let mut tx = server.db.begin().await?;
    // The same token again within a minute is an app that asks for two things at once, or did not get our answer. The
    // key is locked, and before any token, because that is also the order in which signing the app out goes.
    let known: Option<(Uuid, bool)> = sqlx::query_as(
        "SELECT key_id, coalesce(used_at < now() - interval '1 minute', false)
         FROM oauth_tokens JOIN device_keys ON device_keys.id = key_id
         WHERE oauth_tokens.hash = $1 AND kind = 'refresh' AND client_id = $2 AND expires_at > now()
         FOR UPDATE OF device_keys",
    )
    .bind(hash_secret(token))
    .bind(client)
    .fetch_optional(&mut tx)
    .await?;
    let Some((key, used_before)) = known else {
        return Ok(None);
    };
    if used_before {
        // Two have this token, and only one of them can be the app. Both are signed out.
        sqlx::query("DELETE FROM device_keys WHERE id = $1")
            .bind(key)
            .execute(&mut tx)
            .await?;
        tx.commit().await?;
        log("refresh_token_used_twice", json!({ "key": key }));
        return Ok(None);
    }
    sqlx::query("UPDATE oauth_tokens SET used_at = coalesce(used_at, now()) WHERE hash = $1")
        .bind(hash_secret(token))
        .execute(&mut tx)
        .await?;
    let tokens = issue(&mut tx, &key.to_string(), client).await?;
    tx.commit().await?;
    Ok(Some(tokens))
}

async fn issue(tx: &mut Tx, key: &str, client: &str) -> Result<Tokens, sqlx::Error> {
    let mut make = async |kind: &str, seconds: u32| {
        let token = format!("aho_{kind}_{}", random_secret());
        sqlx::query(
            "INSERT INTO oauth_tokens (hash, key_id, kind, client_id, expires_at)
             VALUES ($1, $2::text::uuid, $3, $4, now() + make_interval(secs => $5))",
        )
        .bind(hash_secret(&token))
        .bind(key)
        .bind(kind)
        .bind(client)
        .bind(f64::from(seconds))
        .execute(&mut *tx)
        .await?;
        Ok::<_, sqlx::Error>(token)
    };
    Ok(Tokens {
        access_token: make("access", ACCESS_SECONDS).await?,
        token_type: "Bearer",
        expires_in: ACCESS_SECONDS,
        refresh_token: make("refresh", REFRESH_SECONDS).await?,
        scope: format!("{SCOPE} offline_access"),
    })
}

/// For the schedule: what is over leaves nothing behind, and an app that cannot come back leaves the list of devices.
pub async fn sweep_agents(server: &Server) -> Result<()> {
    for over in [
        "DELETE FROM oauth_codes WHERE expires_at < now()",
        "DELETE FROM oauth_tokens WHERE expires_at < now() OR used_at < now() - interval '30 days'",
        "DELETE FROM device_keys WHERE scope = 'agent'
           AND NOT EXISTS (SELECT 1 FROM oauth_tokens WHERE key_id = device_keys.id)",
    ] {
        sqlx::query(over).execute(&server.db).await?;
    }
    Ok(())
}
