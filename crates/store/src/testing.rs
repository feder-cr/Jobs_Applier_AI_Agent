//! For tests: a real Postgres database made for one test and dropped after it, and the lines of the log.
use std::cell::RefCell;

use serde_json::Value;
use sqlx::postgres::PgConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection};
use uuid::Uuid;

use crate::db::{Db, options};
use crate::migrations::migrate;
use crate::settings::Hidden;

thread_local! {
    // A test and its tasks share one thread, so each hears itself alone.
    static HEARD: RefCell<String> = const { RefCell::new(String::new()) };
}

pub(crate) fn hear(line: &str) {
    HEARD.with_borrow_mut(|heard| heard.extend([line, "\n"]));
}

/// What this test has logged since it was asked last, read as whoever collects the log reads it: line by line.
pub fn heard() -> Vec<Value> {
    let heard = HEARD.take();
    let read = |line| serde_json::from_str(line).expect("each line of the log is JSON");
    heard.lines().map(read).collect()
}

/// A database of this test's own, dropped with it.
pub struct TestDatabase {
    name: String,
    postgres: PgConnectOptions,
    pub db: Db,
}

impl TestDatabase {
    /// With every table and nobody in them.
    pub async fn new() -> Self {
        let made = Self::empty().await;
        migrate(&made.options()).await.expect("the migrations apply");
        made
    }

    pub async fn empty() -> Self {
        let address = std::env::var("TEST_DATABASE_URL").unwrap_or("postgres://127.0.0.1:5432/postgres".into());
        let postgres = options(&Hidden::new(address)).expect("TEST_DATABASE_URL is the address of a Postgres");
        let name = format!("rust_store_{}", Uuid::new_v4().simple());
        on_postgres(&postgres, format!("CREATE DATABASE {name}")).await;
        Self {
            db: Db::new(postgres.clone().database(&name)),
            name,
            postgres,
        }
    }

    pub fn options(&self) -> PgConnectOptions {
        self.postgres.clone().database(&self.name)
    }

    /// Its address, for a program that is not this one: without what sqlx alone would understand in it.
    pub fn address(&self) -> String {
        let mut address = self.options().to_url_lossy();
        address.set_query(None);
        address.into()
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let (postgres, sql) = (
            self.postgres.clone(),
            format!("DROP DATABASE {} WITH (FORCE)", self.name),
        );
        // The test's own runtime may be ending, and cannot be waited for from inside.
        let dropped = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime starts");
            runtime.block_on(on_postgres(&postgres, sql));
        });
        if dropped.join().is_err() {
            eprintln!("{} was left behind", self.name);
        }
    }
}

async fn on_postgres(postgres: &PgConnectOptions, sql: String) {
    let mut on = postgres.connect().await.expect("Postgres answers at TEST_DATABASE_URL");
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(&mut on)
        .await
        .expect("tests may make and drop databases");
    on.close().await.expect("Postgres says goodbye");
}
