//! When a search finds nothing: what it could let go of. Only our own pages ask for it, so it has no address in the API.
use serde::{Deserialize, Serialize};

/// What can be let go of, named as the field of a search that holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Filter {
    PayFrom,
    Company,
    Visa,
    Workplace,
    Level,
    Field,
    Employment,
    /// Lets go of the days: as far back as there are jobs.
    PostedWithinDays,
    NoClearance,
    ExcludeCompany,
    Exclude,
}

/// One filter less, and what comes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WayOut {
    pub without: Filter,
    /// How many jobs one search finds then. There is always one.
    pub jobs: usize,
    /// Whether there can be more of them.
    pub more: bool,
}
