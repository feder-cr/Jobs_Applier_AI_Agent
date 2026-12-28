//! What AIHawk remembers on this computer, in one SQLite file, the same one the version in Python kept: the jobs that were
//! tried, and what was asked of the API and not yet answered. The applications themselves are the API's; the rows here are
//! a copy, so that a job is never sent twice.

use crate::home::beside;
use crate::posting;
use crate::wording::sent_word;
use chrono::{SecondsFormat, Utc};
use contract::{Application, ApplicationStatus, JobDetail, JobUrl, RequestId, WhichJob};
use rusqlite::{Connection, OptionalExtension, Result, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::time::Duration;
use std::{fs, io};
use uuid::Uuid;

/// The table of the version that opened a browser, column by column: that version still opens this file.
const SCHEMA: &str = include_str!("schema.sql");
/// Columns the table did not always have.
const LATER_COLUMNS: [(&str, &str); 5] = [
    ("cost", "REAL"),
    ("reason", "TEXT"),
    ("key", "TEXT"),
    ("application_id", "TEXT"),
    ("api_status", "TEXT"),
];
/// 7: the applications go through the API. Every row has the key of its posting, whichever version wrote it.
const VERSION: i64 = 7;

/// A job the person asked to apply to, with what they call it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wanted {
    #[serde(flatten)]
    pub which: WhichJob,
    pub title: String,
    pub company: String,
}

impl Wanted {
    pub fn address(url: &str) -> Self {
        Self {
            which: WhichJob::Address {
                job_url: JobUrl::new(url),
            },
            title: String::new(),
            company: String::new(),
        }
    }

    /// As the person gives it: its id, or its address.
    pub fn name(&self) -> &str {
        match &self.which {
            WhichJob::Listing { listing_id } => listing_id.as_str(),
            WhichJob::Address { job_url } => job_url.as_str(),
        }
    }
}

impl From<&JobDetail> for Wanted {
    fn from(JobDetail { job, .. }: &JobDetail) -> Self {
        Self {
            which: WhichJob::Listing {
                listing_id: job.listing_id.clone(),
            },
            title: job.title.clone(),
            company: job.company.clone(),
        }
    }
}

/// Jobs the person asked to apply to, kept before the API is asked: the same id asked again is the same applications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: RequestId,
    pub review: bool,
    pub jobs: Vec<Wanted>,
}

impl Request {
    /// Whether it is the yes to these jobs, in whichever order.
    pub fn is_for(&self, jobs: &[Wanted], review: bool) -> bool {
        let names = |jobs: &[Wanted]| jobs.iter().map(|job| job.name().to_owned()).collect::<BTreeSet<_>>();
        self.review == review && names(&self.jobs) == names(jobs)
    }
}

/// A job that was tried: what it was, when, how it went, and what the page said when an earlier version kept that.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tried {
    pub company: String,
    pub title: String,
    pub url: String,
    pub status: String,
    pub when: String,
    pub note: String,
    pub evidence: String,
    pub final_url: String,
    pub screenshot: String,
    pub page_text: String,
}

impl Tried {
    fn read(row: &Row<'_>) -> Result<Self> {
        let or_empty = |name| row.get(name).map(Option::<String>::unwrap_or_default);
        let either = |first, second| {
            let first = or_empty(first)?;
            if first.is_empty() { row.get(second) } else { Ok(first) }
        };
        Ok(Self {
            company: row.get("company")?,
            title: row.get("title")?,
            url: row.get("url")?,
            status: either("api_status", "status")?,
            when: either("sent_at", "updated")?,
            note: or_empty("note")?,
            evidence: or_empty("verdict_evidence")?,
            final_url: or_empty("final_url")?,
            screenshot: or_empty("screenshot")?,
            page_text: or_empty("page_text")?,
        })
    }
}

#[derive(Debug)]
pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(folder) = path.parent() {
            // SQLite says it when there is no folder to write in.
            let _ = fs::create_dir_all(folder);
        }
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(SCHEMA)?;
        if version(&db)? < VERSION {
            // Another run may have started the same upgrade: this one waits for it, and looks again.
            let alone = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if version(&alone)? < VERSION {
                upgrade(&alone)?;
                alone.commit()?;
            }
        }
        Ok(Self { db })
    }

    /// The postings an earlier version sent, by their keys: the API does not know of them.
    pub fn sent_before(&self) -> Result<SentBefore> {
        let mut sent = self
            .db
            .prepare("SELECT key FROM jobs WHERE application_id IS NULL AND status IN ('submitted', 'unconfirmed')")?;
        let keys = sent.query_map([], |row| row.get::<_, Option<String>>(0))?;
        Ok(SentBefore(keys.filter_map(Result::transpose).collect::<Result<_>>()?))
    }

    /// The applications as the API tells them, kept beside the jobs of an earlier version.
    pub fn keep(&mut self, applications: &[Application]) -> Result<()> {
        let writing = self.db.transaction()?;
        for application in applications {
            write(&writing, application)?;
        }
        writing.commit()
    }

    /// Every job tried, the newest first.
    pub fn tried(&self) -> Result<Vec<Tried>> {
        let mut rows = self.db.prepare(
            "SELECT * FROM jobs WHERE status IN ('submitted', 'unconfirmed', 'refused', 'blocked', 'failed') \
             ORDER BY COALESCE(sent_at, updated) DESC",
        )?;
        rows.query_map([], Tried::read)?.collect()
    }

    pub fn add_request(&self, jobs: &[Wanted], review: bool) -> Result<Request> {
        let request = Request {
            id: RequestId::new(Uuid::new_v4().to_string()),
            review,
            jobs: jobs.to_vec(),
        };
        let jobs =
            serde_json::to_string(jobs).map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))?;
        self.db.execute(
            "INSERT INTO requests VALUES (?, ?, ?, ?)",
            params![request.id.as_str(), review, jobs, now()],
        )?;
        Ok(request)
    }

    /// The oldest first. One that is still here was asked and its answer never came: AIHawk was closed, or the connection
    /// was lost.
    pub fn requests(&self) -> Result<Vec<Request>> {
        let mut rows = self
            .db
            .prepare("SELECT id, review, jobs FROM requests ORDER BY rowid")?;
        let read = rows.query_map([], |row| {
            let jobs: String = row.get(2)?;
            Ok((row.get::<_, String>(0)?, row.get(1)?, jobs))
        })?;
        let mut requests = Vec::new();
        for row in read {
            let (id, review, jobs) = row?;
            // One that cannot be read is no yes that could be given again.
            if let Ok(jobs) = serde_json::from_str(&jobs) {
                let id = RequestId::new(id);
                requests.push(Request { id, review, jobs });
            }
        }
        Ok(requests)
    }

    pub fn end_request(&self, request: &Request) -> Result<()> {
        self.db
            .execute("DELETE FROM requests WHERE id = ?", [request.id.as_str()])
            .map(|_| ())
    }

    /// One value of AIHawk's own state.
    pub fn state(&self, name: &str) -> Result<Option<String>> {
        self.db
            .query_row("SELECT value FROM state WHERE name = ?", [name], |row| row.get(0))
            .optional()
    }

    pub fn set_state(&self, name: &str, value: &str) -> Result<()> {
        self.db
            .execute(
                "INSERT OR REPLACE INTO state (name, value) VALUES (?, ?)",
                [name, value],
            )
            .map(|_| ())
    }

    pub fn forget_state(&self, name: &str) -> Result<()> {
        self.db.execute("DELETE FROM state WHERE name = ?", [name]).map(|_| ())
    }
}

/// The postings an earlier version sent, under whichever link.
#[derive(Debug, Default)]
pub struct SentBefore(HashSet<String>);

impl SentBefore {
    pub fn has(&self, url: &str) -> bool {
        self.0.contains(&posting::key_of(url))
    }
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

fn version(db: &Connection) -> Result<i64> {
    db.query_row("PRAGMA user_version", [], |row| row.get(0))
}

fn upgrade(db: &Connection) -> Result<()> {
    let mut read = db.prepare("PRAGMA table_info(jobs)")?;
    let columns: HashSet<String> = read.query_map([], |row| row.get("name"))?.collect::<Result<_>>()?;
    for (name, kind) in LATER_COLUMNS.iter().filter(|(name, _)| !columns.contains(*name)) {
        db.execute(&format!("ALTER TABLE jobs ADD COLUMN {name} {kind}"), [])?;
    }
    let mut read = db.prepare("SELECT rowid, url FROM jobs")?;
    let rows: Vec<(i64, String)> = read
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<Result<_>>()?;
    for (row, url) in rows {
        db.execute(
            "UPDATE jobs SET key = ? WHERE rowid = ?",
            params![posting::key_of(&url), row],
        )?;
    }
    db.execute("CREATE INDEX IF NOT EXISTS jobs_key ON jobs (key)", [])?;
    db.pragma_update(None, "user_version", VERSION)
}

/// What the API's statuses are for an earlier version: one on its way is never to be sent again either.
const fn for_an_earlier_version(status: ApplicationStatus) -> &'static str {
    match status {
        ApplicationStatus::Sent => "submitted",
        ApplicationStatus::Failed => "failed",
        _ => "unconfirmed",
    }
}

fn write(db: &Connection, item: &Application) -> Result<()> {
    let id = item.application_id.as_str();
    let was: Option<Option<String>> = db
        .query_row("SELECT api_status FROM jobs WHERE application_id = ?", [id], |row| {
            row.get(0)
        })
        .optional()?;
    if was.flatten().as_deref() == Some(item.status.as_str()) {
        return Ok(());
    }
    let url = item.url.as_deref().unwrap_or_default();
    let key = (!url.is_empty()).then(|| posting::key_of(url));
    let status = for_an_earlier_version(item.status);
    db.execute(
        "INSERT INTO jobs (id, company, title, location, url, apply_url, description, first_seen, updated, application_id, key) \
         VALUES (?1, ?2, ?3, '', ?4, ?4, '', ?5, ?6, ?7, ?8) ON CONFLICT(id) DO NOTHING",
        params![
            format!("application:{id}"),
            item.company.as_deref().unwrap_or_default(),
            item.title.as_deref().unwrap_or_default(),
            url,
            item.created_at.as_str(),
            now(),
            id,
            key
        ],
    )?;
    let (message, reason) = item
        .failure
        .as_ref()
        .map_or(("", ""), |failure| (&failure.message, &failure.reason));
    db.execute(
        "UPDATE jobs SET api_status = ?, status = ?, sent_at = ?, note = ?, reason = ?, updated = ? WHERE application_id = ?",
        params![
            item.status.as_str(),
            status,
            item.sent_at.as_ref().map(|at| at.as_str()),
            message,
            reason,
            item.updated_at.as_str(),
            id
        ],
    )?;
    if let Some(key) = key.filter(|_| status != "failed") {
        // The same posting as an earlier version listed it: were that version put back, it would offer to send it again.
        db.execute(
            "DELETE FROM jobs WHERE key = ? AND application_id IS NULL AND status NOT IN ('submitted', 'unconfirmed')",
            [key],
        )?;
    }
    Ok(())
}

const COLUMNS: [&str; 10] = [
    "When",
    "Company",
    "Role",
    "Status",
    "What the page said",
    "Posting",
    "Final address",
    "Screenshot",
    "What was filled",
    "Page text",
];

/// `applied.csv`, written whole beside itself and moved over the old one, so it is never half written.
pub fn write_applied(path: &Path, tried: &[Tried]) -> io::Result<()> {
    // The mark tells a spreadsheet that it is UTF-8.
    let mut file = String::from("\u{feff}");
    file += &row(COLUMNS.map(Into::into));
    for item in tried {
        let said = if item.evidence.is_empty() {
            &item.note
        } else {
            &item.evidence
        };
        file += &row([
            item.when.as_str().into(),
            item.company.as_str().into(),
            item.title.as_str().into(),
            sent_word(&item.status),
            said.into(),
            item.url.as_str().into(),
            item.final_url.as_str().into(),
            item.screenshot.as_str().into(),
            item.note.as_str().into(),
            item.page_text.as_str().into(),
        ]);
    }
    let beside = beside(path);
    fs::write(&beside, file)?;
    fs::rename(beside, path)
}

fn row(cells: [std::borrow::Cow<'_, str>; 10]) -> String {
    let cells = cells.map(|cell| {
        // A spreadsheet runs a cell that starts like a formula; such a cell is written as text.
        let is_formula = cell.starts_with(['=', '+', '-', '@', '\t', '\r']);
        let cell = if is_formula {
            format!("'{cell}")
        } else {
            cell.into_owned()
        };
        if cell.contains([',', '"', '\r', '\n']) {
            format!("\"{}\"", cell.replace('"', "\"\""))
        } else {
            cell
        }
    });
    cells.join(",") + "\r\n"
}

#[cfg(test)]
mod tests;
