//! Numbers, times, places and states in the few words a page has room for.

use chrono::{DateTime, TimeDelta, Utc};
use contract::{Application, ApplicationStatus, Job, Time, Workplace};

/// How a state looks beside its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tone {
    Working,
    Waiting,
    Done,
    Unsure,
    Failed,
}

/// One application's state in a few words.
pub fn status_words(app: &Application) -> (&'static str, Tone) {
    match app.status {
        ApplicationStatus::Sending if app.review => ("Working on the form", Tone::Working),
        ApplicationStatus::Sending => ("Sending", Tone::Working),
        ApplicationStatus::NeedsReview => ("Ready to review", Tone::Waiting),
        ApplicationStatus::NeedsAnswers => ("Needs your answers", Tone::Waiting),
        ApplicationStatus::Sent if app.confirmed == Some(true) => ("Sent and confirmed", Tone::Done),
        ApplicationStatus::Sent => ("Sent", Tone::Done),
        ApplicationStatus::NotConfirmed => ("May have arrived", Tone::Unsure),
        ApplicationStatus::Failed => ("Not sent", Tone::Failed),
    }
}

/// Why one was not sent, in the few words a row has room for. The page of the application has the whole sentence.
pub fn why_not(reason: &str) -> &'static str {
    match reason {
        "job_closed" => "Job closed",
        "already_applied" => "Applied before",
        "missing_candidate_fields" | "missing_fields" => "Details missing",
        "invalid_candidate" => "Check your details",
        "answer_rejected" => "Answer not taken",
        "screened_out" | "sandbox_declined" => "Screened out",
        "employer_account_required" => "Needs an account",
        "employer_account_exists" => "Sign in there",
        "employer_verification_failed" => "Email not confirmed",
        "email_code_not_received" => "Code did not arrive",
        "identity_verification_required" => "Asks for your ID",
        "assessment_required" => "Asks for a test",
        "manual_step_required" => "Needs you there",
        "upload_required" => "Asks for a document",
        "resume_upload_failed" => "Resume not taken",
        "invalid_resume" => "Resume not read",
        "bot_protection" => "Stopped by the site",
        "site_unavailable" => "Site did not answer",
        "application_limit_reached" => "Limit reached",
        "unsupported_listing" => "Not possible here",
        "unsupported_screening_fields" => "Asks for an ID",
        "review_rejected" => "You said no",
        "review_expired" => "Not read in time",
        "answers_expired" => "Not answered in time",
        "application_held" => "On hold",
        "cancelled" => "Cancelled",
        _ => "Not sent",
    }
}

/// 1000 as "1,000".
pub fn number(count: i64) -> String {
    let digits = count.unsigned_abs().to_string();
    let mut written = String::from(if count < 0 { "-" } else { "" });
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            written.push(',');
        }
        written.push(digit);
    }
    written
}

/// "1 job", "2 jobs".
pub fn plural(count: i64, one: &str) -> String {
    plural_as(count, one, &format!("{one}s"))
}

/// "1 reply", "2 replies".
pub fn plural_as(count: i64, one: &str, many: &str) -> String {
    format!("{} {}", number(count), if count == 1 { one } else { many })
}

/// $6, $0.06, $9.50.
pub fn dollars(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let (whole, part) = (number(cents.abs() / 100), cents.abs() % 100);
    if part == 0 {
        format!("{sign}${whole}")
    } else {
        format!("{sign}${whole}.{part:02}")
    }
}

/// How long ago, or how long until, in one unit: "now", "12 min", "3 h", "5 d", then the date.
pub fn roughly(time: &Time, now: DateTime<Utc>) -> String {
    let Some(at) = time.utc() else { return String::new() };
    let rounded = |span: TimeDelta, unit: TimeDelta| (span + unit / 2).num_seconds() / unit.num_seconds();
    let [minute, hour, day] = [TimeDelta::minutes(1), TimeDelta::hours(1), TimeDelta::days(1)];
    let minutes = rounded((now - at).abs(), minute);
    let span = TimeDelta::minutes(minutes);
    match minutes {
        0 => "now".into(),
        1..60 => format!("{minutes} min"),
        _ if span < hour * 48 => format!("{} h", rounded(span, hour)),
        _ if span < day * 31 => format!("{} d", rounded(span, day)),
        _ => at.format("%b %-d").to_string(),
    }
}

/// "79 KB", "1.5 MB".
pub fn file_size(bytes: i64) -> String {
    const KB: i64 = 1024;
    if bytes < KB * KB {
        format!("{} KB", ((bytes + KB / 2) / KB).max(1))
    } else {
        format!("{:.1} MB", bytes as f64 / (KB * KB) as f64)
    }
}

pub const fn workplace_name(workplace: Workplace) -> &'static str {
    match workplace {
        Workplace::Remote => "Remote",
        Workplace::Hybrid => "Hybrid",
        Workplace::Onsite => "On site",
    }
}

/// "Berlin, Germany and 2 more", with the way of working when it adds something.
pub fn place_words(job: &Job) -> String {
    let way = job.workplace.map_or("", workplace_name);
    let place = and_more(job.locations.iter().map(String::as_str));
    if place.is_empty() {
        way.into()
    } else if way.is_empty() || place.to_lowercase().contains(&way.to_lowercase()) {
        place
    } else {
        format!("{place}, {}", way.to_lowercase())
    }
}

/// The place and the way of working, for where each has a sign of its own: what is said by one is not said again by the
/// other.
pub fn where_words(job: &Job) -> (String, &'static str) {
    let Some(workplace) = job.workplace else {
        return (and_more(distinct(job.locations.iter().map(String::as_str))), "");
    };
    let places = job.locations.iter().map(|place| only_place(place, workplace));
    (and_more(distinct(places)), workplace_name(workplace))
}

fn distinct<'a>(places: impl Iterator<Item = &'a str>) -> impl Iterator<Item = &'a str> {
    let mut seen = Vec::new();
    places.filter(move |place| {
        let new = !place.is_empty() && !seen.contains(place);
        seen.push(place);
        new
    })
}

fn and_more<'a>(mut places: impl Iterator<Item = &'a str>) -> String {
    let first = places.next().unwrap_or_default();
    match places.count() {
        0 => first.into(),
        more => format!("{first} and {more} more"),
    }
}

/// Europe of "Remote, Europe", and US of "Remote (US)". What cannot be taken apart, as "Remote or New York", stays.
fn only_place(place: &str, way: Workplace) -> &str {
    if says_no_place(place) {
        return "";
    }
    if let Some(rest) = after_way(place, way) {
        let inner = rest
            .trim_start()
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(')'));
        if let Some(inner) = inner.filter(|inner| !inner.contains(['(', ')'])) {
            return inner;
        }
        if let Some(place) = after_break(rest) {
            return place;
        }
    }
    let ends = |at: usize| after_way(&place[at..], way);
    let starts = place.char_indices().map(|(at, _)| at);
    let mut before = starts.filter_map(|at| match ends(at) {
        Some("") => before_break(&place[..at]),
        Some(")") => place[..at].strip_suffix('(').map(str::trim_end),
        _ => None,
    });
    before.next().unwrap_or(place)
}

/// Whether nothing is there but ways of working: "Hybrid Remote", "Remote or On-site".
fn says_no_place(place: &str) -> bool {
    let word = |text| {
        let way = Workplace::ALL.iter().find_map(|way| after_way(text, *way));
        way.or_else(|| after(text, "or")).or_else(|| after(text, "and"))
    };
    let mut rest = place;
    while let Some(next) = word(rest) {
        rest = next.trim_start_matches(|one| is_blank(one) || is_dash(one) || ",;:|/&()".contains(one));
        if rest.is_empty() {
            return true;
        }
        if rest.len() == next.len() {
            return false;
        }
    }
    false
}

/// What follows a way of working at the start of a text: " (US)" in "Fully remote (US)".
fn after_way(text: &str, way: Workplace) -> Option<&str> {
    match way {
        Workplace::Remote => {
            let how = after(text, "fully ").or_else(|| after(text, "100% "));
            after(how.unwrap_or(text), "remote")
        }
        Workplace::Hybrid => after(text, "hybrid"),
        Workplace::Onsite => {
            let on = after(text, "on")?;
            after(
                on.strip_prefix(|one| is_blank(one) || is_dash(one)).unwrap_or(on),
                "site",
            )
        }
    }
}

/// What follows `start`, written in capitals or not.
fn after<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    let (found, rest) = text.split_at_checked(start.len())?;
    found.eq_ignore_ascii_case(start).then_some(rest)
}

/// What follows a sign that parts two things. A dash has to have a blank beside it: "Remote-first" is one word.
fn after_break(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches(is_blank);
    let next = match rest.strip_prefix([',', ';', ':', '|', '/']) {
        Some(next) => next,
        None if rest.len() < text.len() => rest.strip_prefix(is_dash)?.trim_start_matches(is_dash),
        None => rest.strip_prefix(is_dash).filter(|next| next.starts_with(is_blank))?,
    };
    Some(next.trim_start_matches(is_blank))
}

/// The same from the other end.
fn before_break(text: &str) -> Option<&str> {
    let rest = text.trim_end_matches(is_blank);
    if let Some(before) = rest.strip_suffix([',', ';', ':', '|', '/']) {
        return Some(before.trim_end_matches(is_blank));
    }
    let before = rest.trim_end_matches(is_dash);
    if before.len() < rest.len() && before.ends_with(is_blank) {
        return Some(before.trim_end_matches(is_blank));
    }
    rest.strip_suffix(is_dash).filter(|_| rest.len() < text.len())
}

fn is_blank(one: char) -> bool {
    one.is_whitespace()
}

fn is_dash(one: char) -> bool {
    matches!(
        one,
        '-' | '\u{58a}' | '\u{5be}' | '\u{2010}'..='\u{2015}' | '\u{301c}' | '\u{fe58}' | '\u{fe63}' | '\u{ff0d}'
    )
}

/// "PM" for Pell & Marlow, "N" for Northwind, and the sign itself for a name of signs.
pub fn initials(name: &str) -> String {
    let words = name
        .split(|one: char| !one.is_alphanumeric())
        .filter(|word| !word.is_empty());
    let letters: String = words
        .take(2)
        .filter_map(|word| word.chars().next())
        .flat_map(char::to_uppercase)
        .collect();
    if letters.is_empty() {
        name.trim().chars().take(1).collect()
    } else {
        letters
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn app(status: &str, review: bool, confirmed: Option<bool>) -> Application {
        serde_json::from_value(json!({
            "applicationId": "app_1", "status": status, "listingId": null, "title": null, "company": null, "url": null,
            "createdAt": "", "updatedAt": "", "sentAt": null, "confirmed": confirmed, "failure": null, "charged": null,
            "questionCount": 0, "review": review, "reviewExpiresAt": null,
        }))
        .unwrap()
    }

    fn job(locations: &[&str], workplace: Option<&str>) -> Job {
        serde_json::from_value(json!({
            "listingId": "lst_1", "title": "", "company": "", "logo": null, "locations": locations, "workplace": workplace,
            "employment": null, "salary": null, "postedAt": null, "url": "", "application": null, "score": null,
        }))
        .unwrap()
    }

    #[test]
    fn every_status_has_words_of_its_own_and_only_what_waits_for_the_person_says_so() {
        let said = ApplicationStatus::ALL
            .iter()
            .map(|status| status_words(&app(status.as_str(), false, None)));
        let said: Vec<_> = said.collect();
        for (at, (words, _)) in said.iter().enumerate() {
            assert!(said[..at].iter().all(|(others, _)| others != words), "{words}");
        }
        let waiting = ApplicationStatus::ALL
            .iter()
            .zip(&said)
            .filter(|(_, (_, tone))| *tone == Tone::Waiting);
        let waiting: Vec<_> = waiting.map(|(status, _)| *status).collect();
        assert_eq!(
            waiting,
            [ApplicationStatus::NeedsReview, ApplicationStatus::NeedsAnswers]
        );
    }

    #[test]
    fn sent_is_called_confirmed_only_when_the_company_confirmed_it() {
        let sent = [Some(true), Some(false), None].map(|confirmed| status_words(&app("sent", true, confirmed)).0);
        assert_eq!(sent, ["Sent and confirmed", "Sent", "Sent"]);
    }

    #[test]
    fn nothing_is_called_sending_before_the_person_has_read_it() {
        let working = [true, false].map(|review| status_words(&app("sending", review, None)).0);
        assert_eq!(working, ["Working on the form", "Sending"]);
    }

    #[test]
    fn an_application_that_may_have_arrived_is_neither_sent_nor_failed() {
        assert_eq!(
            status_words(&app("not_confirmed", true, None)),
            ("May have arrived", Tone::Unsure)
        );
    }

    #[test]
    fn a_row_says_why_one_was_not_sent_and_never_more_than_it_knows() {
        let said = ["job_closed", "review_rejected", "a_new_reason"].map(why_not);
        assert_eq!(said, ["Job closed", "You said no", "Not sent"]);
        let known = "job_closed already_applied missing_candidate_fields missing_fields invalid_candidate \
             answer_rejected screened_out sandbox_declined employer_account_required employer_account_exists \
             employer_verification_failed email_code_not_received identity_verification_required \
             assessment_required manual_step_required upload_required resume_upload_failed invalid_resume \
             bot_protection site_unavailable application_limit_reached unsupported_listing \
             unsupported_screening_fields review_rejected review_expired answers_expired application_held \
             cancelled";
        for reason in known.split(' ') {
            assert_ne!(why_not(reason), "Not sent", "{reason}");
        }
    }

    #[test]
    fn numbers_read_as_people_write_them() {
        let counted = [1, 2, 1000, 1_234_567].map(|count| plural(count, "application"));
        assert_eq!(
            counted,
            [
                "1 application",
                "2 applications",
                "1,000 applications",
                "1,234,567 applications"
            ]
        );
        assert_eq!(
            [600, 1500, 6, 950, 123_456, -50].map(dollars),
            ["$6", "$15", "$0.06", "$9.50", "$1,234.56", "-$0.50"]
        );
        assert_eq!([12, 81_234, 1_572_864].map(file_size), ["1 KB", "79 KB", "1.5 MB"]);
        assert_eq!([1_048_575, 1_048_576].map(file_size), ["1024 KB", "1.0 MB"]);
    }

    #[test]
    fn time_is_told_in_one_unit_before_and_after() {
        let now: DateTime<Utc> = "2026-12-20T12:00:00Z".parse().unwrap();
        let at = |minutes| roughly(&(now + TimeDelta::minutes(minutes)).into(), now);
        let said = [0, -12, 47 * 60, 48 * 60, -90, -5 * 1440, -31 * 1440].map(at);
        assert_eq!(said, ["now", "12 min", "47 h", "2 d", "2 h", "5 d", "Nov 19"]);
        assert_eq!(roughly(&Time::new("soon"), now), "");
    }

    #[test]
    fn a_place_says_how_the_work_is_done_only_when_that_adds_something() {
        assert_eq!(
            place_words(&job(&["Berlin, Germany"], Some("hybrid"))),
            "Berlin, Germany, hybrid"
        );
        assert_eq!(place_words(&job(&["Remote, US"], Some("remote"))), "Remote, US");
        assert_eq!(
            place_words(&job(&["Berlin", "Lyon", "Oslo"], None)),
            "Berlin and 2 more"
        );
        assert_eq!(place_words(&job(&[], Some("remote"))), "Remote");
    }

    #[test]
    fn a_place_and_a_way_of_working_each_with_a_sign_of_its_own_are_not_said_twice() {
        let said = [
            ("Remote, Europe", "Europe"),
            ("Remote - US", "US"),
            ("Remote (Any State)", "Any State"),
            ("Austin, TX (Remote)", "Austin, TX"),
            ("Remote", ""),
            ("", ""),
            ("Remoteville, ON", "Remoteville, ON"),
            ("London / Remote", "London"),
            ("Remote; US", "US"),
            ("Remote (US)", "US"),
            ("London – Fully Remote", "London"),
            ("London- 100% remote", "London"),
            ("Remote — US", "US"),
            ("Fully Remote", ""),
            ("Hybrid Remote", ""),
            ("Remote or On-site", ""),
            ("Remote -US", "US"),
            ("Remote- US", "US"),
            ("Berlin -Remote", "Berlin"),
            ("Berlin -- Remote", "Berlin"),
            ("Remote and Hybrid (On site)", ""),
            ("Berlin-Remote", "Berlin-Remote"),
            ("RemoteHybrid", "RemoteHybrid"),
            // What cannot be taken apart is left as the company wrote it.
            ("Remote or New York", "Remote or New York"),
            ("Remote (US) or London (UK)", "Remote (US) or London (UK)"),
            ("US Remote", "US Remote"),
            ("Remote-first, Berlin", "Remote-first, Berlin"),
        ];
        for (location, place) in said {
            assert_eq!(
                where_words(&job(&[location], Some("remote"))),
                (place.into(), "Remote"),
                "{location}"
            );
        }
        assert_eq!(
            where_words(&job(&["Berlin, Germany"], Some("hybrid"))),
            ("Berlin, Germany".into(), "Hybrid")
        );
        assert_eq!(
            where_words(&job(&["Oslo, On site"], Some("onsite"))),
            ("Oslo".into(), "On site")
        );
        assert_eq!(
            where_words(&job(&["Remote, Europe"], None)),
            ("Remote, Europe".into(), "")
        );
        assert_eq!(
            where_words(&job(&["Remote", "Oslo", "Lyon", "Oslo"], Some("remote"))).0,
            "Oslo and 1 more"
        );
    }

    #[test]
    fn a_company_without_a_logo_has_its_first_letters() {
        let names = [
            "Pell & Marlow",
            "Northwind",
            "3M",
            "élan vital group",
            "日本 会社",
            "🦊",
            " ",
        ]
        .map(initials);
        assert_eq!(names, ["PM", "N", "3", "ÉV", "日会", "🦊", ""]);
    }
}
