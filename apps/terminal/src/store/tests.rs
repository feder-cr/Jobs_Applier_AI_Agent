use super::*;
use crate::site::Site;
use contract::JobUrl;
use std::thread;

const V6: &str = include_str!("../../../../tests/stores/v6.sql");
/// How the version that opened a browser read the table, word for word: a store from here must still open there.
const BEFORE_KNOWN: &str = "SELECT count(*) FROM jobs WHERE id = ?1 OR (key = ?2 AND url LIKE 'http%')";
const BEFORE_WORDS: [&str; 7] = [
    "submitted",
    "unconfirmed",
    "refused",
    "blocked",
    "failed",
    "new",
    "scored",
];

struct Place {
    folder: tempfile::TempDir,
}

impl Place {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
        }
    }

    /// With the store of an earlier version in it.
    fn from_before(more: &str) -> Self {
        let place = Self::new();
        place.bare().execute_batch(&format!("{V6}\n{more}")).unwrap();
        place
    }

    fn path(&self) -> std::path::PathBuf {
        self.folder.path().join("jobs.db")
    }

    fn bare(&self) -> Connection {
        Connection::open(self.path()).unwrap()
    }

    fn store(&self) -> Store {
        Store::open(&self.path()).unwrap()
    }
}

fn application(status: &str, url: &str, number: usize) -> Application {
    let site = Site::new();
    site.state().jobs[0]["url"] = url.into();
    for _ in 0..number {
        site.add("lst_0", status);
    }
    let item = site.state().applications.pop().unwrap();
    contract::read(item).unwrap()
}

fn listing(id: &str) -> Wanted {
    Wanted {
        which: WhichJob::Listing { listing_id: id.into() },
        title: "Engineer".into(),
        company: "Acme".into(),
    }
}

#[test]
fn a_store_of_an_earlier_version_opens_with_all_it_had() {
    let place = Place::from_before("");
    let store = place.store();
    let tried = store.tried().unwrap();
    let said: Vec<_> = tried
        .iter()
        .map(|item| (item.company.as_str(), sent_word(&item.status)))
        .collect();
    let expected = [
        ("Umbrella", "not sent"),
        ("Initech", "refused by the form"),
        ("Globex", "not sent"),
        ("Northwind", "sent, not confirmed"),
        ("Acme", "sent and confirmed"),
    ];
    assert_eq!(said, expected.map(|(company, word)| (company, word.into())));
    assert_eq!(store.requests().unwrap(), []);
}

#[test]
fn a_job_sent_before_is_known_under_its_other_links_and_one_only_tried_is_not() {
    let sent = Place::from_before("").store().sent_before().unwrap();
    assert!(sent.has("https://acme.wd5.myworkdayjobs.com/en-US/Careers/job/Munich/Another-Title_R-7?source=board"));
    assert!(sent.has("https://jobs.example.com/northwind/12/"));
    assert!(!sent.has("https://jobs.example.com/globex/3") && !sent.has("https://jobs.example.com/new"));
}

#[test]
fn two_runs_that_open_an_old_store_at_once_both_get_it() {
    let place = Place::from_before("");
    let other = place.bare();
    other.execute_batch(&format!("{SCHEMA} BEGIN IMMEDIATE")).unwrap();
    thread::scope(|on| {
        let mine = on.spawn(|| place.store());
        // It has seen the old number by now, and waits to write.
        thread::sleep(Duration::from_millis(300));
        let first = "ALTER TABLE jobs ADD COLUMN application_id TEXT; ALTER TABLE jobs ADD COLUMN api_status TEXT;";
        other
            .execute_batch(&format!("{first} PRAGMA user_version = {VERSION}; COMMIT"))
            .unwrap();
        assert!(mine.join().is_ok());
    });
}

#[test]
fn a_store_from_before_it_had_every_column_opens() {
    let older = "DROP INDEX jobs_key; ALTER TABLE jobs DROP COLUMN key; ALTER TABLE jobs DROP COLUMN reason;
        ALTER TABLE jobs DROP COLUMN cost; PRAGMA user_version = 2;";
    let sent = Place::from_before(older).store().sent_before().unwrap();
    assert!(sent.has("https://acme.wd5.myworkdayjobs.com/en-US/External/job/Berlin/Backend-Engineer_R-7"));
}

#[test]
fn an_application_is_kept_once_and_follows_what_the_api_says_of_it() {
    let place = Place::new();
    let mut store = place.store();
    let mut item = application("sending", "https://jobs.example.com/0", 1);
    store.keep(&[item.clone(), item.clone()]).unwrap();
    let status = |store: &Store| {
        store
            .tried()
            .unwrap()
            .iter()
            .map(|one| one.status.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(status(&store), ["sending"]);
    item.status = ApplicationStatus::Sent;
    store.keep(&[item]).unwrap();
    assert_eq!(status(&store), ["sent"]);
    assert_eq!(store.tried().unwrap()[0].company, "Northwind Robotics");
    assert!(
        !store.sent_before().unwrap().has("https://jobs.example.com/0"),
        "the API knows of it"
    );
}

#[test]
fn a_store_from_here_still_opens_in_the_version_that_opened_a_browser() {
    let place = Place::from_before("");
    let mut store = place.store();
    // Sent here under another link of a job that version had only tried, and one that waits.
    let sent = application("sent", "https://jobs.example.com/globex/3?utm_source=x", 1);
    let waits = application("needs_review", "https://jobs.example.com/fresh", 2);
    store.keep(&[sent, waits]).unwrap();
    store.add_request(&[listing("lst_1")], true).unwrap();
    drop(store);

    let before = place.bare();
    // It runs its own steps only on a store with a lower number than its last one, 6.
    assert_eq!(version(&before).unwrap(), 7);
    let mut rows = before.prepare("SELECT url, status FROM jobs").unwrap();
    let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
    let rows: std::collections::HashMap<String, String> = rows.map(Result::unwrap).collect();
    // Every status is one it has a word for, and both of these are never to be sent again.
    assert!(
        rows.values().all(|status| BEFORE_WORDS.contains(&status.as_str())),
        "{rows:?}"
    );
    assert_eq!(rows["https://jobs.example.com/globex/3?utm_source=x"], "submitted");
    assert_eq!(rows["https://jobs.example.com/fresh"], "unconfirmed");
    // The row of the try that failed gave way: the job would have been offered there again.
    assert!(!rows.contains_key("https://jobs.example.com/globex/3"));
    for url in ["https://jobs.example.com/globex/3", "https://jobs.example.com/fresh"] {
        let known = before.query_row(BEFORE_KNOWN, [url, &posting::key_of(url)], |row| row.get::<_, i64>(0));
        assert_eq!(known, Ok(1), "{url}");
    }
    assert_eq!(place.store().requests().unwrap().len(), 1);
}

#[test]
fn what_was_asked_is_there_until_it_is_answered() {
    let place = Place::new();
    let store = place.store();
    let first = store
        .add_request(&[listing("lst_1"), Wanted::address("https://jobs.example.com/2")], true)
        .unwrap();
    let second = store.add_request(&[listing("lst_1")], false).unwrap();
    drop(store);
    let store = place.store();
    assert_eq!(store.requests().unwrap(), [first.clone(), second.clone()]);
    assert_ne!(first.id, second.id);
    let other_way_round = [Wanted::address("https://jobs.example.com/2"), listing("lst_1")];
    assert!(first.is_for(&other_way_round, true) && !first.is_for(&other_way_round, false));
    assert!(!first.is_for(&[listing("lst_1")], true) && second.is_for(&[listing("lst_1")], false));
    store.end_request(&first).unwrap();
    assert_eq!(store.requests().unwrap(), [second]);
}

/// The version in Python wrote it, and asks for these jobs again under the same id.
#[test]
fn what_the_version_in_python_asked_is_read() {
    let place = Place::new();
    drop(place.store());
    let jobs = r#"[{"listingId": "lst_1", "title": "Engineer", "company": "Acme"},
        {"jobUrl": "https://jobs.example.com/2", "title": "", "company": ""}]"#;
    let written = "INSERT INTO requests VALUES ('req_1', 1, ?, '2026-12-23T10:00:00+00:00')";
    place.bare().execute(written, [jobs]).unwrap();
    let mut request = place.store().requests().unwrap();
    let request = request.pop().unwrap();
    assert!(request.review && request.id.as_str() == "req_1");
    assert_eq!(request.jobs[0], listing("lst_1"));
    let job_url = JobUrl::new("https://jobs.example.com/2");
    assert_eq!(request.jobs[1].which, WhichJob::Address { job_url });
}

#[test]
fn applied_csv_has_the_columns_and_a_page_cannot_make_a_formula_of_a_cell() {
    let place = Place::new();
    let path = place.folder.path().join("applied.csv");
    let tried = Tried {
        company: "=HYPERLINK(\"http://x\")".into(),
        title: "+1 Engineer".into(),
        url: "https://u".into(),
        status: "submitted".into(),
        when: "2026-11-04T08:00:00".into(),
        note: "filled".into(),
        evidence: "@cmd evidence".into(),
        final_url: "https://u/thanks".into(),
        screenshot: "/shots/h.png".into(),
        page_text: "page text\nline two".into(),
    };
    write_applied(&path, &[tried]).unwrap();
    // Byte for byte what the version in Python wrote of the same.
    let expected = "\u{feff}When,Company,Role,Status,What the page said,Posting,Final address,Screenshot,What was filled,\
        Page text\r\n2026-11-04T08:00:00,\"'=HYPERLINK(\"\"http://x\"\")\",'+1 Engineer,sent and confirmed,'@cmd evidence,\
        https://u,https://u/thanks,/shots/h.png,filled,\"page text\nline two\"\r\n";
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    assert!(!path.with_file_name("applied.csv.tmp").exists());
}

#[test]
fn a_status_this_version_does_not_know_is_said_as_it_comes() {
    assert_eq!(sent_word("waiting_for_sun"), "waiting for sun");
}
