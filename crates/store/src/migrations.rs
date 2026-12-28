//! Applies the files of `migrations`, each once and whole. A table of the database remembers which it has.
use sqlx::postgres::PgConnectOptions;
use sqlx::{Connection, Executor, PgConnection};

macro_rules! migrations {
    ($($name:literal)*) => {
        &[$(($name, include_str!(concat!("../migrations/", $name)))),*]
    };
}

/// In the order of their names, which are what the table remembers.
const FILES: &[(&str, &str)] = migrations![
    "001_people.sql"
    "002_applications.sql"
    "003_service.sql"
    "004_purchases.sql"
    "020_resume_builder.sql"
    "040_agents.sql"
    "041_your_ai.sql"
    "042_claude_plan.sql"
    "043_jobs_for_anyone.sql"
    "044_checked_background.sql"
];

/// Any number, the same in every run: two deploys at once take turns.
const LOCK: i64 = 7_231_402;

#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    #[error("{0} was not applied: {1}")]
    File(&'static str, sqlx::Error),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Returns the files it applied.
pub async fn migrate(options: &PgConnectOptions) -> Result<Vec<&'static str>, MigrationError> {
    apply(options, FILES).await
}

async fn apply(
    options: &PgConnectOptions,
    files: &[(&'static str, &'static str)],
) -> Result<Vec<&'static str>, MigrationError> {
    let mut on = PgConnection::connect_with(options).await?;
    let mut applied = Vec::new();
    for &(name, sql) in files {
        // The lock belongs to the transaction and not to the session, so this also works through a pooler.
        let mut turn = on.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(LOCK)
            .execute(&mut *turn)
            .await?;
        turn.execute(
            "CREATE TABLE IF NOT EXISTS migrations (name text PRIMARY KEY, applied_at timestamptz NOT NULL DEFAULT now())",
        )
        .await?;
        let new = sqlx::query("INSERT INTO migrations (name) VALUES ($1) ON CONFLICT DO NOTHING")
            .bind(name)
            .execute(&mut *turn)
            .await?
            .rows_affected();
        if new == 1 {
            sqlx::raw_sql(sql)
                .execute(&mut *turn)
                .await
                .map_err(|error| MigrationError::File(name, error))?;
            applied.push(name);
        }
        turn.commit().await?;
    }
    on.close().await?;
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestDatabase;

    #[tokio::test]
    async fn a_file_that_fails_leaves_nothing_behind_and_stops_the_rest() {
        let home = TestDatabase::empty().await;
        let files = [
            ("1", "CREATE TABLE one ()"),
            ("2", "CREATE TABLE two (); SELECT nothing FROM nowhere"),
            ("3", "CREATE TABLE three ()"),
        ];
        let failed = apply(&home.options(), &files).await.unwrap_err();
        assert!(failed.to_string().starts_with("2 was not applied: "), "{failed}");
        let tables: Vec<String> =
            sqlx::query_scalar("SELECT tablename::text FROM pg_tables WHERE schemaname = 'public' ORDER BY 1")
                .fetch_all(&home.db)
                .await
                .unwrap();
        assert_eq!(tables, ["migrations", "one"]);
        let kept: Vec<String> = sqlx::query_scalar("SELECT name FROM migrations")
            .fetch_all(&home.db)
            .await
            .unwrap();
        assert_eq!(kept, ["1"]);
    }
}
