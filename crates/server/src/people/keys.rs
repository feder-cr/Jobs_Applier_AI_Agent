//! AIHawk keys: one for each browser, terminal, agent or linked computer a person signed in on.

use chrono::{DateTime, Utc};
use contract::{ApiError, ApiKey, DeviceKey, KeyId};
use sqlx::PgExecutor;
use store::PersonId;
use store::seal::{hash_secret, random_secret};
use uuid::Uuid;

use crate::{Result, Server};

/// What a key opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Scope {
    /// All a person can do.
    Person,
    /// Only taking and answering AI tasks.
    Computer,
    /// An app that was let in. Its key opens nothing, because the app comes with tokens of its own.
    Agent,
}

/// The person behind a request, and the key they came with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub id: PersonId,
    pub email: String,
    pub key_id: KeyId,
}

/// The key itself is shown this once and never stored.
#[derive(Debug)]
pub struct NewKey {
    pub api_key: ApiKey,
    pub key_id: KeyId,
}

pub async fn create_key(
    on: impl PgExecutor<'_>,
    person: PersonId,
    device: &str,
    scope: Scope,
) -> Result<NewKey, sqlx::Error> {
    let api_key = format!("ahk_{}", random_secret());
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO device_keys (person_id, hash, scope, device) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(person)
    .bind(hash_secret(&api_key))
    .bind(scope)
    .bind(device)
    .fetch_one(on)
    .await?;
    Ok(NewKey {
        api_key: ApiKey::new(api_key),
        key_id: id.to_string().into(),
    })
}

/// The person a key belongs to. Whoever asks names the one scope it serves, so a key made for something narrower opens
/// nothing by accident.
pub async fn find_key(server: &Server, key: &ApiKey, scope: Scope) -> Result<Option<Person>, sqlx::Error> {
    let written_as_ours = key.secret().strip_prefix("ahk_").is_some_and(|secret| {
        secret.len() == 43
            && secret
                .bytes()
                .all(|one| one.is_ascii_alphanumeric() || matches!(one, b'_' | b'-'))
    });
    if !written_as_ours {
        return Ok(None);
    }
    let found: Option<(PersonId, String, Uuid)> = sqlx::query_as(
        "WITH used AS (
           UPDATE device_keys SET last_used_at = now()
           WHERE hash = $1 AND scope = $2 AND (last_used_at IS NULL OR last_used_at < now() - interval '1 minute')
         )
         SELECT people.id, people.email, device_keys.id
         FROM device_keys JOIN people ON people.id = device_keys.person_id
         WHERE device_keys.hash = $1 AND device_keys.scope = $2",
    )
    .bind(hash_secret(key.secret()))
    .bind(scope)
    .fetch_optional(&server.db)
    .await?;
    Ok(found.map(|(id, email, key)| Person {
        id,
        email,
        key_id: key.to_string().into(),
    }))
}

pub async fn list_keys(server: &Server, person: &Person) -> Result<Vec<DeviceKey>> {
    #[derive(sqlx::FromRow)]
    struct Row {
        id: Uuid,
        device: String,
        created_at: DateTime<Utc>,
        last_used_at: Option<DateTime<Utc>>,
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, device, created_at, last_used_at FROM device_keys WHERE person_id = $1 ORDER BY created_at DESC, id",
    )
    .bind(person.id)
    .fetch_all(&server.db)
    .await?;
    let shown = |row: Row| {
        let key_id = KeyId::from(row.id.to_string());
        DeviceKey {
            current: key_id == person.key_id,
            key_id,
            device: row.device,
            created_at: row.created_at.into(),
            last_used_at: row.last_used_at.map(Into::into),
        }
    };
    Ok(rows.into_iter().map(shown).collect())
}

/// For the schedule: a browser forgets its key after 180 days, and what nobody used for as long opens nothing any more.
pub async fn sweep_keys(server: &Server) -> Result<()> {
    sqlx::query(
        "DELETE FROM device_keys
         WHERE scope = 'person' AND coalesce(last_used_at, created_at) < now() - interval '180 days'",
    )
    .execute(&server.db)
    .await?;
    Ok(())
}

pub async fn revoke_key(server: &Server, person: &Person, key: &KeyId) -> Result<()> {
    let key = if key.as_str() == KeyId::CURRENT {
        &person.key_id
    } else {
        key
    };
    // Compared as text, because what arrives in an address need not be a UUID.
    let gone = sqlx::query("DELETE FROM device_keys WHERE person_id = $1 AND id::text = $2")
        .bind(person.id)
        .bind(key.as_str())
        .execute(&server.db)
        .await?;
    if gone.rows_affected() == 0 {
        return Err(ApiError::new(404, "key_not_found", "This device is not signed in any more.").into());
    }
    Ok(())
}
