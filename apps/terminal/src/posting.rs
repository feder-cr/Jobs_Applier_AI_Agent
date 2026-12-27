//! The key a posting is known by, from its link: the same posting under two links has one key, so that a job sent under
//! one of them is not sent again under the other.

use regex::Regex;
use std::sync::LazyLock;

struct Patterns {
    scheme: Regex,
    tracking: Regex,
    ending: Regex,
    workday: Regex,
    workday_site: Regex,
    smartrecruiters: Regex,
    greenhouse: Regex,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| {
    let read = |pattern| Regex::new(pattern).expect("a test uses every pattern");
    Patterns {
        scheme: read(r"^https?://(www\.)?"),
        // Parameters that say where a visitor came from, not which posting this is.
        tracking: read(r"[?&](utm_[a-z]+|gh_src|source|src|ref|lever-[a-z-]+|trk|jobPipeline)=[^&#]*"),
        ending: read(r"(/apply|/application|/)?([?#].*)?\z"),
        workday: read(r"^([a-z0-9-]+)\.wd[0-9]+\.myworkdayjobs\.com/.*_([^_/]+)\z"),
        workday_site: read(r"^wd[0-9]+\.myworkdaysite\.com/(?:|.*?/)recruiting/([^/]+)/.*_([^_/]+)\z"),
        smartrecruiters: read(r"^(?:jobs|careers|api)\.smartrecruiters\.com/(?:|.*?/)([0-9]{12,})(?:-|/|\z)"),
        greenhouse: read(r"^(job-boards|boards)(\.eu)?\.greenhouse\.io/"),
    }
});

/// Without its scheme, `www`, tracking parameters and a trailing `/apply` or `/application`. What is left of the query
/// stays: on some sites it is what names the posting.
fn link_of(url: &str) -> String {
    let bare = PATTERNS.scheme.replace(url, "");
    let link = PATTERNS.tracking.replace_all(&bare, "");
    PATTERNS.ending.replace(&link, "$2").to_lowercase()
}

/// Workday serves one posting under its company's career sites, with or without the language or the city in the path, and
/// on myworkdaysite.com too: the company and the requisition id at the end are the posting. SmartRecruiters serves one
/// under jobs., careers. and api., with a slug and a query that vary: its numeric id is the posting. Greenhouse serves one
/// from several hosts.
pub fn key_of(url: &str) -> String {
    let link = link_of(url);
    let on_workday = PATTERNS
        .workday
        .captures(&link)
        .or_else(|| PATTERNS.workday_site.captures(&link));
    if let Some(found) = on_workday {
        return format!("workday:{}:{}", &found[1], &found[2]);
    }
    if let Some(found) = PATTERNS.smartrecruiters.captures(&link) {
        return format!("smartrecruiters:{}", &found[1]);
    }
    PATTERNS.greenhouse.replace(&link, "greenhouse.io/").into_owned()
}
