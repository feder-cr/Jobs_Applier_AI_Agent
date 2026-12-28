//! Numbers, times, places and states in the few words a page has room for.

use chrono::{DateTime, TimeDelta, TimeZone, Utc};
use contract::{Application, ApplicationStatus, Job, Time, Workplace, is_blank};
use std::borrow::Cow;

/// How a state looks beside its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tone {
    /// It is the person's turn.
    Waiting,
    Working,
    Sent,
    /// Sent, and the company said so.
    Confirmed,
    Unsure,
    Failed,
}

/// Where one application stands, in the few words of a row.
pub fn status_words(app: &Application) -> (Cow<'static, str>, Tone) {
    let (words, tone) = match app.status {
        ApplicationStatus::NeedsReview | ApplicationStatus::NeedsAnswers if app.question_count > 0 => {
            let left = format!("{} left", plural(app.question_count, "question"));
            return (left.into(), Tone::Waiting);
        }
        ApplicationStatus::Sending if !app.review => ("Sending", Tone::Working),
        ApplicationStatus::Sent if app.confirmed == Some(true) => ("Confirmed", Tone::Confirmed),
        ApplicationStatus::Failed => {
            let why = app
                .failure
                .as_ref()
                .map_or("Not sent", |failure| why_not(&failure.reason));
            (why, Tone::Failed)
        }
        status => status_alone(status),
    };
    (words.into(), tone)
}

/// The same where nothing but the status is known, as beside a job.
pub const fn status_alone(status: ApplicationStatus) -> (&'static str, Tone) {
    match status {
        ApplicationStatus::Sending => ("Filling in the form", Tone::Working),
        ApplicationStatus::NeedsReview => ("Ready to review", Tone::Waiting),
        ApplicationStatus::NeedsAnswers => ("Needs your answers", Tone::Waiting),
        ApplicationStatus::Sent => ("Sent", Tone::Sent),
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

/// What lies between two moments, in one unit.
enum Span {
    Now,
    Minutes(i64),
    Hours(i64),
    Days(i64),
}

/// Rounded, as people do it: 6.9 days are 7.
fn span(between: TimeDelta) -> Span {
    let rounded = |unit: TimeDelta| (between + unit / 2).num_seconds() / unit.num_seconds();
    let minutes = rounded(TimeDelta::minutes(1));
    match minutes {
        ..=0 => Span::Now,
        1..60 => Span::Minutes(minutes),
        60..1410 => Span::Hours(rounded(TimeDelta::hours(1))),
        _ => Span::Days(rounded(TimeDelta::days(1))),
    }
}

/// How long ago, and from a day on the days of the calendar: what was on the evening before last was not yesterday.
fn since<Zone: TimeZone>(at: DateTime<Utc>, now: &DateTime<Zone>) -> Span {
    match span(now.to_utc() - at) {
        Span::Days(_) => {
            let day = at.with_timezone(&now.timezone()).date_naive();
            match (now.date_naive() - day).num_days() {
                0 => Span::Hours((now.to_utc() - at).num_hours()),
                days => Span::Days(days),
            }
        }
        shorter => shorter,
    }
}

/// How old something is, for the end of a row: "now", "12 min", "3 h", "Yesterday", "2 days", and after a month the
/// date. The days are those of the zone that `now` is in, so it should be the person's.
pub fn age<Zone: TimeZone>(time: &Time, now: &DateTime<Zone>) -> String {
    let Some(at) = time.utc() else { return String::new() };
    match since(at, now) {
        Span::Now => "now".into(),
        Span::Minutes(count) => format!("{count} min"),
        Span::Hours(count) => format!("{count} h"),
        Span::Days(1) => "Yesterday".into(),
        Span::Days(count @ ..=30) => format!("{count} days"),
        Span::Days(_) => day(time, &now.timezone()),
    }
}

/// The same inside a sentence: "3 hours ago", "yesterday", "9 days ago".
pub fn ago<Zone: TimeZone>(time: &Time, now: &DateTime<Zone>) -> String {
    let Some(at) = time.utc() else { return String::new() };
    match since(at, now) {
        Span::Now => "now".into(),
        Span::Minutes(count) => format!("{} ago", plural(count, "minute")),
        Span::Hours(count) => format!("{} ago", plural(count, "hour")),
        Span::Days(1) => "yesterday".into(),
        Span::Days(count @ ..=30) => format!("{count} days ago"),
        Span::Days(_) => day(time, &now.timezone()),
    }
}

/// How long something still waits: "2 days left", "20 h left". Empty when its time is over.
pub fn left(until: &Time, now: DateTime<Utc>) -> String {
    let Some(at) = until.utc().filter(|at| *at > now) else {
        return String::new();
    };
    match span(at - now) {
        Span::Now => "1 min left".into(),
        Span::Minutes(count) => format!("{count} min left"),
        Span::Hours(count) => format!("{count} h left"),
        Span::Days(count) => format!("{} left", plural(count, "day")),
    }
}

/// "December 29"
pub fn day<Zone: TimeZone>(time: &Time, zone: &Zone) -> String {
    let at = time.utc().map(|at| at.with_timezone(zone).naive_local());
    at.map_or_else(String::new, |at| at.format("%B %-d").to_string())
}

/// "Today, 9:12 AM", "Yesterday, 8:24 AM", "December 21, 7:32 PM"
pub fn moment<Zone: TimeZone>(time: &Time, now: &DateTime<Zone>) -> String {
    let Some(at) = time.utc().map(|at| at.with_timezone(&now.timezone()).naive_local()) else {
        return String::new();
    };
    let on = match (now.date_naive() - at.date()).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => day(time, &now.timezone()),
    };
    format!("{on}, {}", at.format("%-I:%M %p"))
}

/// "79 KB", "1.5 MB".
pub fn file_size(bytes: i64) -> String {
    const KB: i64 = 1024;
    const MB: i64 = KB * KB;
    if bytes < MB {
        return format!("{} KB", ((bytes + KB / 2) / KB).max(1));
    }
    let tenths = (bytes * 10 + MB / 2) / MB;
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

pub const fn workplace_name(workplace: Workplace) -> &'static str {
    match workplace {
        Workplace::Remote => "Remote",
        Workplace::Hybrid => "Hybrid",
        Workplace::Onsite => "On site",
    }
}

/// A job's place and way of working in one piece: "Berlin and 2 more, hybrid", "Remote in Europe".
pub fn place_words(job: &Job) -> String {
    let (place, way) = where_words(job);
    if place.is_empty() {
        way.into()
    } else if way.is_empty() || place.to_lowercase().contains(&way.to_lowercase()) {
        place
    } else if job.workplace == Some(Workplace::Remote) {
        format!("{way} in {place}")
    } else {
        format!("{place}, {}", way.to_lowercase())
    }
}

/// The place and the way of working, for where each has a sign of its own: what is said by one is not said again by the
/// other. A place is the city alone, so that both fit in a row.
pub fn where_words(job: &Job) -> (String, &'static str) {
    let places = job.locations.iter().map(|place| {
        let place = job.workplace.map_or(place.as_str(), |way| only_place(place, way));
        city(place)
    });
    (and_more(distinct(places)), job.workplace.map_or("", workplace_name))
}

/// "Austin" of "Austin, TX". What is not one city stays as the company wrote it: "Remote, Europe", "Oslo, Lyon and Rome".
fn city(place: &str) -> &str {
    let is_several =
        place.contains(['/', ';', '|', '&', '(']) || [" or ", " and "].iter().any(|word| place.contains(word));
    match place.split_once(',') {
        Some((city, _)) if !is_several && Workplace::ALL.iter().all(|way| after_way(city, *way).is_none()) => {
            city.trim_end_matches(is_blank)
        }
        _ => place,
    }
}

/// "€3,500 to €4,200/mo". Pay is a year's when nothing else is said.
pub fn pay_words(salary: &str) -> String {
    const PERIODS: [(&str, &str); 4] = [
        (" a year", ""),
        (" a month", "/mo"),
        (" a week", "/wk"),
        (" an hour", "/h"),
    ];
    let short = PERIODS
        .iter()
        .find_map(|(long, short)| Some(format!("{}{short}", salary.strip_suffix(long)?)));
    short.unwrap_or_else(|| salary.into())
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
            .trim_start_matches(is_blank)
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
        Some(")") => place[..at]
            .strip_suffix('(')
            .map(|place| place.trim_end_matches(is_blank)),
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

fn is_dash(one: char) -> bool {
    matches!(
        one,
        '-' | '\u{58a}' | '\u{5be}' | '\u{2010}'..='\u{2015}' | '\u{301c}' | '\u{fe58}' | '\u{fe63}' | '\u{ff0d}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    fn app(status: &str, review: bool, confirmed: Option<bool>, open: i64) -> Application {
        serde_json::from_value(json!({
            "applicationId": "app_1", "status": status, "listingId": null, "title": null, "company": null, "url": null,
            "createdAt": "", "updatedAt": "", "sentAt": null, "confirmed": confirmed, "failure": null, "charged": null,
            "questionCount": open, "review": review, "reviewExpiresAt": null,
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
        let said: Vec<_> = ApplicationStatus::ALL
            .iter()
            .map(|status| status_alone(*status))
            .collect();
        for (at, (words, _)) in said.iter().enumerate() {
            assert!(said[..at].iter().all(|(others, _)| others != words), "{words}");
        }
        let waiting = ApplicationStatus::ALL
            .iter()
            .filter(|status| status_alone(**status).1 == Tone::Waiting);
        assert_eq!(
            waiting.collect::<Vec<_>>(),
            [&ApplicationStatus::NeedsReview, &ApplicationStatus::NeedsAnswers]
        );
    }

    #[test]
    fn what_waits_for_the_person_says_how_many_questions_are_left() {
        let said = [
            ("needs_review", 1),
            ("needs_answers", 3),
            ("needs_review", 0),
            ("needs_answers", 0),
        ]
        .map(|(status, open)| status_words(&app(status, true, None, open)));
        let words = [
            "1 question left",
            "3 questions left",
            "Ready to review",
            "Needs your answers",
        ];
        assert_eq!(said, words.map(|words| (words.into(), Tone::Waiting)));
        assert_eq!(status_words(&app("sending", true, None, 2)).1, Tone::Working);
    }

    #[test]
    fn sent_is_called_confirmed_only_when_the_company_confirmed_it() {
        let sent = [Some(true), Some(false), None].map(|confirmed| status_words(&app("sent", true, confirmed, 0)));
        let plain = ("Sent".into(), Tone::Sent);
        assert_eq!(sent, [("Confirmed".into(), Tone::Confirmed), plain.clone(), plain]);
    }

    #[test]
    fn nothing_is_called_sending_before_the_person_has_read_it() {
        let working = [true, false].map(|review| status_words(&app("sending", review, None, 0)).0);
        assert_eq!(working, ["Filling in the form", "Sending"]);
    }

    #[test]
    fn an_application_that_may_have_arrived_is_neither_sent_nor_failed() {
        assert_eq!(
            status_words(&app("not_confirmed", true, None, 0)),
            ("May have arrived".into(), Tone::Unsure)
        );
    }

    #[test]
    fn one_that_was_not_sent_says_why() {
        let mut failed = app("failed", true, None, 0);
        assert_eq!(status_words(&failed), ("Not sent".into(), Tone::Failed));
        failed.failure =
            serde_json::from_value(json!({"reason": "job_closed", "message": "", "canRetry": false})).unwrap();
        assert_eq!(status_words(&failed), ("Job closed".into(), Tone::Failed));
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
        let counted = [1, 2, 100, 1000, 1_234_567].map(|count| plural(count, "application"));
        assert_eq!(
            counted,
            [
                "1 application",
                "2 applications",
                "100 applications",
                "1,000 applications",
                "1,234,567 applications"
            ]
        );
        assert_eq!(
            [0, 600, 1500, 6, 950, 123_456, -50].map(dollars),
            ["$0", "$6", "$15", "$0.06", "$9.50", "$1,234.56", "-$0.50"]
        );
        assert_eq!([12, 81_234, 1_572_864].map(file_size), ["1 KB", "79 KB", "1.5 MB"]);
        assert_eq!(
            [1_048_575, 1_048_576, 1_310_720].map(file_size),
            ["1024 KB", "1.0 MB", "1.3 MB"]
        );
    }

    #[test]
    fn an_age_is_told_in_one_unit() {
        let now: DateTime<Utc> = "2026-12-20T12:00:00Z".parse().unwrap();
        let at = |minutes| Time::from(now - TimeDelta::minutes(minutes));
        let ages = [
            (-5, "now", "now"),
            (0, "now", "now"),
            (1, "1 min", "1 minute ago"),
            (59, "59 min", "59 minutes ago"),
            (60, "1 h", "1 hour ago"),
            (19 * 60, "19 h", "19 hours ago"),
            (24 * 60, "Yesterday", "yesterday"),
            (28 * 60, "Yesterday", "yesterday"),
            (2 * 1440, "2 days", "2 days ago"),
            (30 * 1440, "30 days", "30 days ago"),
            (31 * 1440, "November 19", "November 19"),
        ];
        for (minutes, short, long) in ages {
            assert_eq!(
                (age(&at(minutes), &now), ago(&at(minutes), &now)),
                (short.into(), long.into())
            );
        }
        let nothing = Time::new("soon");
        assert_eq!(
            [
                age(&nothing, &now),
                ago(&nothing, &now),
                left(&nothing, now),
                moment(&nothing, &now)
            ],
            [""; 4]
        );
    }

    #[test]
    fn a_day_is_one_of_the_persons_own_calendar() {
        let now: DateTime<Utc> = "2026-12-20T00:30:00Z".parse().unwrap();
        let west = now.with_timezone(&FixedOffset::west_opt(8 * 3600).unwrap());
        let east = now.with_timezone(&FixedOffset::east_opt(3600).unwrap());
        // 4:30 PM on the 19th in the west, 1:30 AM on the 20th in the east.
        let evening = Time::new("2026-12-18T22:00:00Z");
        assert_eq!([age(&evening, &west), age(&evening, &east)], ["Yesterday", "2 days"]);
        let night = Time::new("2026-12-19T08:05:00Z");
        assert_eq!(
            [moment(&night, &west), moment(&night, &east)],
            ["Today, 12:05 AM", "Yesterday, 9:05 AM"]
        );
        assert_eq!(moment(&Time::new("2026-12-11T19:32:00Z"), &now), "December 11, 7:32 PM");
        assert_eq!(day(&Time::new("2026-12-29T03:00:00Z"), &west.timezone()), "December 28");
        // Almost a whole day later it is still the same day.
        let late: DateTime<Utc> = "2026-12-20T23:55:00Z".parse().unwrap();
        assert_eq!(age(&Time::new("2026-12-20T00:05:00Z"), &late), "23 h");
    }

    #[test]
    fn what_waits_says_how_long_it_still_does() {
        let now: DateTime<Utc> = "2026-12-20T12:00:00Z".parse().unwrap();
        let said =
            [9936, 20 * 60, 24 * 60, 12, 0, -5].map(|minutes| left(&(now + TimeDelta::minutes(minutes)).into(), now));
        assert_eq!(said, ["7 days left", "20 h left", "1 day left", "12 min left", "", ""]);
        assert_eq!(left(&(now + TimeDelta::seconds(5)).into(), now), "1 min left");
    }

    #[test]
    fn a_place_says_how_the_work_is_done_only_when_that_adds_something() {
        let said = [
            (vec!["Berlin, Germany"], Some("hybrid"), "Berlin, hybrid"),
            (vec!["Remote, Europe"], Some("remote"), "Remote in Europe"),
            (vec!["Remote or New York"], Some("remote"), "Remote or New York"),
            (vec!["Remote\u{feff}"], Some("remote"), "Remote"),
            (vec!["Berlin", "Lyon", "Oslo"], None, "Berlin and 2 more"),
            (vec![], Some("remote"), "Remote"),
            (vec![], None, ""),
        ];
        for (locations, way, words) in said {
            assert_eq!(place_words(&job(&locations, way)), words);
        }
    }

    #[test]
    fn a_place_is_the_city_alone_unless_it_is_more_than_one() {
        let said = [
            ("Portland, OR", "Portland"),
            ("Frankfurt am Main, Hesse, Germany", "Frankfurt am Main"),
            ("Europe", "Europe"),
            ("Remote, Europe", "Remote, Europe"),
            ("Oslo, Lyon and Rome", "Oslo, Lyon and Rome"),
            ("Austin, TX or Denver, CO", "Austin, TX or Denver, CO"),
            ("Austin, TX / Denver, CO", "Austin, TX / Denver, CO"),
        ];
        for (location, place) in said {
            assert_eq!(where_words(&job(&[location], None)).0, place);
        }
        // Two offices of one city are one place.
        assert_eq!(where_words(&job(&["Berlin, Germany", "Berlin"], None)).0, "Berlin");
    }

    #[test]
    fn pay_in_a_row_names_its_time_only_when_it_is_not_a_year() {
        let said = [
            "€75k to €95k a year",
            "€3,500 to €4,200 a month",
            "$900 a week",
            "From $45 an hour",
            "€70k",
        ]
        .map(pay_words);
        assert_eq!(
            said,
            ["€75k to €95k", "€3,500 to €4,200/mo", "$900/wk", "From $45/h", "€70k"]
        );
    }

    #[test]
    fn a_place_and_a_way_of_working_each_with_a_sign_of_its_own_are_not_said_twice() {
        let said = [
            ("Remote, Europe", "Europe"),
            ("Remote - US", "US"),
            ("Remote (Any State)", "Any State"),
            ("Austin, TX (Remote)", "Austin"),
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
            ("Berlin".into(), "Hybrid")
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
}
