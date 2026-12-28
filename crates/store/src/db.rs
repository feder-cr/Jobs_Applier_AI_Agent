//! The database: a pool that gives up on what takes too long, transactions, and one person at a time.
use std::time::Duration;

use futures_util::{FutureExt, StreamExt, TryFutureExt, future::BoxFuture, stream, stream::BoxStream};
use serde::Deserialize;
use serde::de::{IntoDeserializer, value};
use sqlx::error::BoxDynError;
use sqlx::postgres::{
    PgConnectOptions, PgPoolOptions, PgQueryResult, PgRow, PgSslMode, PgStatement, PgTypeInfo, PgValueRef,
};
use sqlx::{
    Connection, Decode, Describe, Either, Error, Execute, Executor, PgPool, PgTransaction, Postgres, SqlStr, Type,
};
use tokio::time::{Instant, timeout_at};
use uuid::Uuid;

use crate::settings::Hidden;

/// Counted here and not by Postgres: connection poolers refuse `statement_timeout` as a connection setting.
const LONGEST_QUERY: Duration = Duration::from_secs(20);
/// A connection whose query was given up answers nothing until that query has ended. It does not keep its place so long.
const LONGEST_RETURN: Duration = Duration::from_secs(2);

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, sqlx::Type, serde::Serialize, serde::Deserialize,
)]
#[sqlx(transparent)]
#[serde(transparent)]
pub struct PersonId(pub Uuid);

impl std::fmt::Display for PersonId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// A text column that holds one of a few names, read as the enum that has them in its JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named<T>(pub T);

impl<T> Type<Postgres> for Named<T> {
    fn type_info() -> PgTypeInfo {
        <str as Type<Postgres>>::type_info()
    }

    fn compatible(kind: &PgTypeInfo) -> bool {
        <str as Type<Postgres>>::compatible(kind)
    }
}

impl<'r, T: Deserialize<'r>> Decode<'r, Postgres> for Named<T> {
    fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
        let name: value::StrDeserializer<'r, value::Error> = value.as_str()?.into_deserializer();
        Ok(Self(T::deserialize(name)?))
    }
}

/// How to reach a database. Every way to it goes through here.
pub fn options(address: &Hidden) -> Result<PgConnectOptions, Error> {
    // sqlx asks for extra_float_digits as it connects, which poolers refuse. No float leaves this database.
    let options = address.reveal().parse::<PgConnectOptions>()?.extra_float_digits(None);
    let here = options.get_socket().is_some() || matches!(options.get_host(), "localhost" | "127.0.0.1" | "::1");
    // In sqlx `sslmode=require` takes any certificate, so what the address asks for is not enough.
    Ok(if here {
        options
    } else {
        options.ssl_mode(PgSslMode::VerifyFull)
    })
}

/// The pool. A query runs on `&db`.
#[derive(Debug, Clone)]
pub struct Db(PgPool);

impl Db {
    /// Connects with the first query. The cache of prepared statements stays on: without it, queries through a pooler
    /// take each other's.
    pub fn new(options: PgConnectOptions) -> Self {
        let pool = PgPoolOptions::new()
            // Every running instance of the server has a pool of its own, and Postgres has one limit for all of them.
            .max_connections(5)
            .idle_timeout(Duration::from_secs(10))
            .acquire_timeout(Duration::from_secs(10))
            .after_release(|connection, _| {
                let answers = connection.ping().map_ok(|()| true).boxed();
                within(LONGEST_RETURN, answers)
            });
        Self(pool.connect_lazy_with(options))
    }

    /// Undone unless it is committed.
    pub async fn begin(&self) -> Result<Tx, Error> {
        soon(self.0.begin().map_ok(Tx).boxed()).await
    }

    pub async fn close(&self) {
        self.0.close().await;
    }
}

/// A transaction. A query runs on `&mut tx`.
#[derive(Debug)]
pub struct Tx(PgTransaction<'static>);

impl Tx {
    pub async fn commit(self) -> Result<(), Error> {
        soon(self.0.commit().boxed()).await
    }
}

/// One at a time for each person, until the transaction ends. Whatever changes more than one of their tables does this
/// first, so that no two of them wait for each other.
pub async fn hold_person(tx: &mut Tx, person: PersonId) -> Result<(), Error> {
    sqlx::query("SELECT 1 FROM people WHERE id = $1 FOR NO KEY UPDATE")
        .bind(person)
        .execute(tx)
        .await?;
    Ok(())
}

/// Each way to run a query, within its time.
macro_rules! runs_queries {
    ($on:ty, $this:ident => $inner:expr) => {
        impl<'c> Executor<'c> for $on {
            type Database = Postgres;

            fn fetch_many<'e, 'q: 'e, E>($this, query: E) -> BoxStream<'e, Result<Either<PgQueryResult, PgRow>, Error>>
            where
                'c: 'e,
                E: 'q + Execute<'q, Postgres>,
            {
                in_time($inner.fetch_many(query))
            }

            fn fetch_optional<'e, 'q: 'e, E>($this, query: E) -> BoxFuture<'e, Result<Option<PgRow>, Error>>
            where
                'c: 'e,
                E: 'q + Execute<'q, Postgres>,
            {
                soon($inner.fetch_optional(query))
            }

            fn prepare_with<'e>($this, sql: SqlStr, kinds: &'e [PgTypeInfo]) -> BoxFuture<'e, Result<PgStatement, Error>>
            where
                'c: 'e,
            {
                soon($inner.prepare_with(sql, kinds))
            }

            fn describe<'e>($this, sql: SqlStr) -> BoxFuture<'e, Result<Describe<Postgres>, Error>>
            where
                'c: 'e,
            {
                soon($inner.describe(sql))
            }
        }
    };
}
runs_queries!(&'c Db, self => (&self.0));
runs_queries!(&'c mut Tx, self => (&mut *self.0));

fn too_slow() -> Error {
    Error::Io(std::io::ErrorKind::TimedOut.into())
}

fn soon<'e, T: 'e>(answer: BoxFuture<'e, Result<T, Error>>) -> BoxFuture<'e, Result<T, Error>> {
    within(LONGEST_QUERY, answer)
}

fn within<'e, T: 'e>(time: Duration, answer: BoxFuture<'e, Result<T, Error>>) -> BoxFuture<'e, Result<T, Error>> {
    tokio::time::timeout(time, answer)
        .map(|answer| answer.unwrap_or_else(|_| Err(too_slow())))
        .boxed()
}

/// The same for rows that come one by one: all of them within the time of one query.
fn in_time<'e, T: Send + 'e>(rows: BoxStream<'e, Result<T, Error>>) -> BoxStream<'e, Result<T, Error>> {
    let until = Instant::now() + LONGEST_QUERY;
    stream::unfold(Some(rows), move |rows| async move {
        let mut rows = rows?;
        match timeout_at(until, rows.next()).await {
            Ok(row) => row.map(|row| (row, Some(rows))),
            Err(_) => Some((Err(too_slow()), None)),
        }
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::TryStreamExt;

    #[test]
    fn the_certificate_of_any_database_elsewhere_is_looked_at_whatever_its_address_asks_for() {
        let mode = |address: &str| options(&Hidden::new(address)).unwrap().get_ssl_mode();
        for there in [
            "postgres://u@db.example.com/x",
            "postgres://u@db.example.com/x?sslmode=disable",
        ] {
            assert!(matches!(mode(there), PgSslMode::VerifyFull), "{there}");
        }
        for here in [
            "postgres://u@127.0.0.1:5491/x",
            "postgres://u@localhost/x",
            "postgres:///x?host=/tmp",
        ] {
            assert!(matches!(mode(here), PgSslMode::Prefer), "{here}");
        }
    }

    #[test]
    fn nothing_is_asked_of_a_database_that_a_pooler_would_refuse() {
        let options = format!("{:?}", options(&Hidden::new("postgres://u@db.example.com/x")).unwrap());
        assert!(options.contains("extra_float_digits: None"), "{options}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_query_that_takes_too_long_is_given_up() {
        let timed_out =
            |error: &Error| matches!(error, Error::Io(cause) if cause.kind() == std::io::ErrorKind::TimedOut);
        let started = Instant::now();
        let never = soon(futures_util::future::pending::<Result<(), Error>>().boxed());
        assert!(timed_out(&never.await.unwrap_err()));
        // One row, and then nothing more.
        let rows = in_time(stream::iter([Ok(1)]).chain(stream::pending()).boxed());
        assert!(timed_out(&rows.try_collect::<Vec<i32>>().await.unwrap_err()));
        assert_eq!(started.elapsed(), 2 * LONGEST_QUERY);
    }
}
