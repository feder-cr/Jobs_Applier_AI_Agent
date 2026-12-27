//! What the database itself promises, on a real one.
use std::time::Duration;

use futures_util::future::join_all;
use serde_json::json;
use sqlx::Error;
use store::log::log_failure;
use store::migrations::migrate;
use store::seal::hash_secret;
use store::testing::{TestDatabase, heard};
use store::{Db, PersonId, hold_person};
use tokio::net::{TcpListener, TcpStream};
use uuid::Uuid;

async fn person(db: &Db, name: &str) -> PersonId {
    sqlx::query_scalar("INSERT INTO people (email, mailbox, terms_version) VALUES ($1, $1, 'test') RETURNING id")
        .bind(name)
        .fetch_one(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn migrations_run_once_also_when_two_deploys_start_together() {
    let home = TestDatabase::empty().await;
    let options = home.options();
    let (one, other) = tokio::join!(migrate(&options), migrate(&options));
    let applied = [one.unwrap(), other.unwrap()].concat();
    let mut files: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/db/migrations"))
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    let mut sorted = applied.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, files, "every file of the folder, once");
    let kept: Vec<String> = sqlx::query_scalar("SELECT name FROM migrations ORDER BY name")
        .fetch_all(&home.db)
        .await
        .unwrap();
    assert_eq!(kept, files);
    assert_eq!(migrate(&options).await.unwrap(), Vec::<&str>::new());
}

#[tokio::test]
async fn a_transaction_keeps_all_of_its_changes_or_none_and_gives_its_connection_back() {
    const ADD: &str = "INSERT INTO rate_limits (key, count, ends_at) VALUES ($1, 1, now())";
    let home = TestDatabase::new().await;
    let mut kept = home.db.begin().await.unwrap();
    sqlx::query(ADD).bind("kept").execute(&mut kept).await.unwrap();
    kept.commit().await.unwrap();
    // More than there are connections.
    for round in 0..8 {
        let mut undone = home.db.begin().await.unwrap();
        sqlx::query(ADD)
            .bind(format!("undone-{round}"))
            .execute(&mut undone)
            .await
            .unwrap();
    }
    let keys: Vec<String> = sqlx::query_scalar("SELECT key FROM rate_limits")
        .fetch_all(&home.db)
        .await
        .unwrap();
    assert_eq!(keys, ["kept"]);
}

#[tokio::test]
async fn whoever_holds_a_person_makes_the_next_one_wait() {
    let home = TestDatabase::new().await;
    let jane = person(&home.db, "jane").await;
    let mut first = home.db.begin().await.unwrap();
    hold_person(&mut first, jane).await.unwrap();
    let next = async {
        let mut second = home.db.begin().await.unwrap();
        hold_person(&mut second, jane).await.unwrap();
        sqlx::query_scalar::<_, i32>("SELECT spent FROM people")
            .fetch_one(&mut second)
            .await
            .unwrap()
    };
    let spend = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        sqlx::query("UPDATE people SET spent = 7")
            .execute(&mut first)
            .await
            .unwrap();
        first.commit().await.unwrap();
    };
    assert_eq!(tokio::join!(next, spend).0, 7);
}

#[tokio::test]
async fn queries_that_were_given_up_do_not_keep_the_places_of_the_next_ones() {
    let home = TestDatabase::empty().await;
    let stuck = (0..5).map(|_| {
        let query = sqlx::query("SELECT pg_sleep(60)").execute(&home.db);
        tokio::time::timeout(Duration::from_millis(300), query)
    });
    assert!(join_all(stuck).await.iter().all(Result::is_err));
    let next: i32 = sqlx::query_scalar("SELECT 1").fetch_one(&home.db).await.unwrap();
    assert_eq!(next, 1);
}

#[tokio::test]
async fn a_commit_that_nobody_answers_is_given_up() {
    let home = TestDatabase::empty().await;
    // Between the server and its database, until the way is cut without a word to either.
    let way = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let there = home.options();
    let options = there.clone().host("127.0.0.1").port(way.local_addr().unwrap().port());
    let (cut, is_cut) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(async move {
        let (mut near, _) = way.accept().await.unwrap();
        let mut far = TcpStream::connect((there.get_host(), there.get_port())).await.unwrap();
        tokio::select! {
            _ = tokio::io::copy_bidirectional(&mut near, &mut far) => {}
            _ = is_cut => std::future::pending().await,
        }
    });
    let mut tx = Db::new(options).begin().await.unwrap();
    sqlx::query("SELECT 1").execute(&mut tx).await.unwrap();
    cut.send(()).unwrap();
    tokio::time::pause();
    let given_up = tokio::time::timeout(Duration::from_secs(60), tx.commit()).await;
    assert!(matches!(given_up, Ok(Err(Error::Io(_)))), "{given_up:?}");
}

fn breaks(done: Result<impl Sized, Error>) -> Option<String> {
    Some(done.err()?.as_database_error()?.constraint()?.to_owned())
}

#[tokio::test]
async fn one_live_attempt_for_each_person_and_job_and_one_live_decision_for_each_form() {
    let home = TestDatabase::new().await;
    let (jane, john) = (person(&home.db, "jane").await, person(&home.db, "john").await);
    let attempt = async |who: PersonId| -> Result<Uuid, Error> {
        sqlx::query_scalar(
            r"INSERT INTO applications (person_id, request_id, job_key, review, request)
              VALUES ($1, $2, 'listing:job_austin', true, '\x00') RETURNING id",
        )
        .bind(who)
        .bind(Uuid::new_v4())
        .fetch_one(&home.db)
        .await
    };
    let first = attempt(jane).await.unwrap();
    attempt(john).await.unwrap();
    assert_eq!(
        breaks(attempt(jane).await).as_deref(),
        Some("applications_one_live_attempt")
    );
    sqlx::query("UPDATE applications SET blocks_job = false WHERE id = $1")
        .bind(first)
        .execute(&home.db)
        .await
        .unwrap();
    let second = attempt(jane).await.unwrap();

    let decide = async |outcome: &str| {
        sqlx::query(
            r"INSERT INTO review_decisions (application_id, review_id, decision, content, key_id, outcome)
              VALUES ($1, 'r1', 'approve', '\x00', $1, $2)",
        )
        .bind(second)
        .bind(outcome)
        .execute(&home.db)
        .await
    };
    decide("refused").await.unwrap();
    decide("sending").await.unwrap();
    assert_eq!(
        breaks(decide("sending").await).as_deref(),
        Some("review_decisions_one_live")
    );
}

#[tokio::test]
async fn a_deleted_person_leaves_nothing_behind() {
    let home = TestDatabase::new().await;
    let gone = person(&home.db, "gone").await;
    let run = async |sql: &'static str| {
        sqlx::query(sql)
            .bind(gone)
            .bind(hash_secret("gone"))
            .execute(&home.db)
            .await
            .unwrap()
    };
    run("INSERT INTO device_keys (person_id, hash, scope, device) VALUES ($1, $2, 'person', 'A test')").await;
    run("INSERT INTO resume_versions (person_id, file_name, bytes, sha256, pdf) VALUES ($1, 'Gone.pdf', 1, $2, $2)")
        .await;
    run("INSERT INTO profiles (person_id, resume_version_id) SELECT $1, id FROM resume_versions WHERE sha256 = $2")
        .await;
    run(
        "INSERT INTO applications (person_id, request_id, job_key, review, request, resume_version_id)
         SELECT $1, id, 'listing:job_austin', true, $2, id FROM resume_versions",
    )
    .await;
    sqlx::query("DELETE FROM people WHERE id = $1")
        .bind(gone)
        .execute(&home.db)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM device_keys) + (SELECT count(*) FROM profiles)
           + (SELECT count(*) FROM resume_versions) + (SELECT count(*) FROM applications)",
    )
    .fetch_one(&home.db)
    .await
    .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn a_row_the_database_refused_is_logged_with_its_codes_and_without_what_was_in_it() {
    let home = TestDatabase::new().await;
    person(&home.db, "jane.doe@example.com").await;
    let twice =
        sqlx::query("INSERT INTO people (email, mailbox, terms_version) SELECT email, mailbox, '1' FROM people")
            .execute(&home.db)
            .await
            .unwrap_err();
    log_failure("request_failed", &twice, json!({}));
    let line = &heard()[0];
    assert_eq!(
        [&line["error"], &line["code"], &line["table"], &line["constraint"]],
        ["database", "23505", "people", "people_mailbox_key"]
    );
    assert!(!line.to_string().contains("jane.doe"));
}
