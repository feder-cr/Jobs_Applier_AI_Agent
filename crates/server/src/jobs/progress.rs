//! How far a search has come. It travels in the cursor, sealed, so nothing about it is kept here.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use contract::ApiError;
use miniz_oxide::deflate::{CompressionLevel, compress_to_vec};
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use rules::search::empty_search;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};
use store::seal::{Purpose, hash_secret};

use super::asker::Asker;
use super::plan::Wish;
use crate::Server;
use crate::service::CatalogJob;

const LONGEST_CURSOR: usize = 4000;
/// Far more than a cursor of ours ever holds.
const LONGEST_PLAIN: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Progress {
    #[serde(deserialize_with = "with_every_filter")]
    pub wish: Wish,
    /// The searches being read, four at most: which of the plan it is, and where the service said to go on.
    pub open: Vec<(usize, Option<String>)>,
    /// The first of the plan that was not begun.
    pub next: usize,
    pub seen: Seen,
}

/// One made by a version before this one may not know every filter.
fn with_every_filter<'de, D: Deserializer<'de>>(from: D) -> Result<Wish, D::Error> {
    let mut wish = json!(empty_search());
    if let Value::Object(filters) = &mut wish {
        filters.extend(Map::deserialize(from)?);
    }
    Wish::deserialize(wish).map_err(D::Error::custom)
}

/// Short hashes of what was shown, one behind the other, so that a later page does not show it again.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Seen(String);

const HASH: usize = 6;

impl Seen {
    /// Whether this one is new. From now on it is known, also as another listing of the same job in the same place.
    pub fn is_new(&mut self, job: &CatalogJob) -> bool {
        let name = format!("{}|{}", job.company_name, job.title).to_lowercase();
        let own = short_hash(&name, &job.locations);
        if self.knows(&own) {
            return false;
        }
        self.0.push_str(&own);
        for other in job.other_listings.iter().flatten() {
            let other = short_hash(&name, &other.locations);
            if !self.knows(&other) {
                self.0.push_str(&other);
            }
        }
        true
    }

    fn knows(&self, hash: &str) -> bool {
        self.0.as_bytes().chunks(HASH).any(|one| one == hash.as_bytes())
    }

    /// The oldest go first. A job shown long ago may then come once more.
    fn forget_a_quarter(&mut self) {
        let quarter = (self.0.len() / HASH).div_ceil(4) * HASH;
        self.0.drain(..quarter);
    }
}

fn short_hash(name: &str, locations: &[String]) -> String {
    let mut locations: Vec<_> = locations.iter().map(String::as_str).collect();
    locations.sort_unstable();
    let words = format!("{name}|{}", locations.join("|").to_lowercase());
    let mut hash = URL_SAFE_NO_PAD.encode(hash_secret(words));
    hash.truncate(HASH);
    hash
}

impl Progress {
    pub fn begin(wish: Wish) -> Self {
        Self {
            wish,
            open: Vec::new(),
            next: 0,
            seen: Seen::default(),
        }
    }

    /// Whether nothing of it was shown yet.
    pub fn is_new(&self) -> bool {
        self.next == 0 && self.seen.0.is_empty()
    }

    /// None when it does not fit, which ends the list. That takes a search of thousands of characters.
    pub fn seal(mut self, server: &Server, asker: &Asker) -> Option<String> {
        loop {
            let plain = json!(self).to_string();
            let plain = compress_to_vec(plain.as_bytes(), CompressionLevel::DefaultLevel as u8);
            let sealed = server
                .settings
                .secret
                .seal(Purpose::JobsCursor, asker.customer(), plain);
            let cursor = URL_SAFE_NO_PAD.encode(sealed);
            if cursor.len() <= LONGEST_CURSOR {
                return Some(cursor);
            }
            if self.seen.0.is_empty() {
                return None;
            }
            self.seen.forget_a_quarter();
        }
    }

    pub fn open(server: &Server, asker: &Asker, cursor: &str) -> Result<Self, ApiError> {
        let read = || {
            let sealed = URL_SAFE_NO_PAD.decode(cursor).ok()?;
            let secret = &server.settings.secret;
            let plain = secret.open(Purpose::JobsCursor, asker.customer(), &sealed).ok()?;
            let plain = decompress_to_vec_with_limit(&plain, LONGEST_PLAIN).ok()?;
            serde_json::from_slice(&plain).ok()
        };
        read().ok_or_else(out_of_date)
    }
}

pub(super) fn out_of_date() -> ApiError {
    ApiError::new(400, "invalid_cursor", "This list is out of date. Search again.")
}
