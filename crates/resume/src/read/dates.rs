//! Dates as resumes write them, in the languages people send.

use super::plain;
use crate::letters::is_capital;
use crate::pattern::patterns;
use regex::{Captures, Regex};
use std::sync::LazyLock;

const ENGLISH: &str = "jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?";

/// Months in German, Spanish, French, Italian, Portuguese and Dutch, in their order.
const OTHERS: [&str; 12] = [
    "ene enero gen gennaio jan janeiro jänner jän januar januari janv janvier",
    "febbraio febrero februar februari fev fevereiro fevr févr fevrier février",
    "maart mar marco março mars marz märz marzo mrt mrz mär",
    "abr abril aprile avr avril",
    "mag maggio mai maio mayo mei",
    "giu giugno juin junho juni junio",
    "juil juillet julho juli julio lug luglio",
    "ago agosto aout août augustus",
    "septembre septiembre set setembro setiembre settembre",
    "octobre octubre okt oktober ott ottobre out outubro",
    "novembre noviembre",
    "dec déc decembre décembre dez dezember dezembro dic dicembre diciembre",
];

/// Longest first, so that "mars" is not taken for "mar".
static SPELLED: LazyLock<String> = LazyLock::new(|| {
    let mut names: Vec<_> = OTHERS.iter().flat_map(|names| names.split(' ')).collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.chars().count()));
    names.join("|")
});

const DAY_AND_YEAR: &str = r"(?:\d{1,2}[/.]){0,2}(?:1[89]|20)\d{2}(?:-\d{2}|\s*[年년]\s*\d{1,2}\s*[月월])?";
/// "Present" in the ways and languages people write it.
const OPEN: &str = r"present|current|now|today|ongoing|(?:till|until|to)\s+(?:date|now)|date\b|actualidad|atualidade|presente|hoy|hoje|aujourd.?hui|pr[eé]sent|en cours|heute|jetzt|oggi|in corso|heden|現在|至今|현재";

static WHEN: LazyLock<String> =
    LazyLock::new(|| format!(r"(?:(?:{ENGLISH}|{})\.?,?\s+(?:de\s+)?)?{DAY_AND_YEAR}", *SPELLED));
static MONTH_YEAR: LazyLock<String> = LazyLock::new(|| {
    format!(
        r"(?:(?:{ENGLISH}|{})\.?,?\s+(?:1[89]|20)\d{{2}}|\d{{1,2}}/(?:1[89]|20)\d{{2}}|(?:1[89]|20)\d{{2}}-\d{{2}})",
        *SPELLED
    )
});

patterns! {
    ENGLISH_MONTH = format!("(?i)^(?:{ENGLISH})$");
    /// Months that are English words too: only in lower case, as those languages print them ("set 2018").
    ENGLISH_LIKE = r"(?i)^(?:set|out|gen)$";
    WITH_DE = r"(?i)^(\p{L}+\.?) de (\d{4})$";
    YEAR_ALONE = r"^[12]\d{3}$";
    EASTERN = r"^(\d{4})\s*[年년]\s*(\d{1,2})\s*[月월]$";
    MONTH_NAMED = r"(?i)^(?:\d{1,2}\.? )?(\p{L}+)\.?,? ([12]\d{3})$";
    DAY_BETWEEN = r"(?i)^(\p{L}+)\.? \d{1,2},? ([12]\d{3})$";
    WITH_DAY = r"^(\d{1,2})[/.](\d{1,2})[/.]([12]\d{3})$";
    MONTH_FIRST = r"^(\d{1,2})[/.-]([12]\d{3})$";
    YEAR_FIRST = r"^([12]\d{3})[/.-](\d{1,2})(?:-\d{1,2})?$";
    /// The names of months in other languages count only as whole words: "gen" is none in "Kaugen 2019".
    RANGE = format!(
        r"(?i)(?:(?:^|[^a-zà-ÿ])(?<start>(?:{})\.?,?\s+(?:de\s+)?{DAY_AND_YEAR})|(?<english>(?:(?:{ENGLISH})\.?,?\s+(?:de\s+)?)?{DAY_AND_YEAR}))\s*(?:–|—|-|to|bis)\s*(?<end>{}|{OPEN})",
        *SPELLED, *WHEN
    );
    STILL = format!("(?i)^(?:{OPEN})$");
    /// The length some profiles print after the dates: "· 4 yrs 11 mos".
    LENGTH = r"(?i)^[·•]?\s*(?:\d+\s*(?:yrs?|mos?|years?|months?)\s*)+$";
    FIRST_WORD = r"^(\p{L}+)[.,]?\s+";
    YEAR = r"(?i)\s*(?:until\s+|to\s+|class of\s+)?((?:1[89]|20)\d{2})(?:[^\d]|$)";
    LEADING = format!(r"(?i)^(?<when>{})(?:\s+(?<rest>.*))?$", *MONTH_YEAR);
    TRAILING = format!(r"(?i)^(?<rest>.*?)(?:\s\(?|\()(?<when>{})\)?$", *MONTH_YEAR);
    /// Words of a title or company: each with a capital, small words aside.
    HEADED = r"^[\p{Lu}\d]\S*(\s+([\p{Lu}\d&|–—-]\S*|of|and|the|for|de|y|et|und))*$";
    /// A line that is only the end of a range: "2021", "Jan 2021", "Present".
    END = format!(r"(?i)^(?:{}|{OPEN})\.?$", *WHEN);
    CUT_RANGE = r"[–—-]\s*(\p{L}+\.?)?$";
    SPACED_MONTH = r"(?:^|[^\p{L}\d])(?<part>(?<letters>(?:\p{L}{1,3} ){1,8}\p{L}{1,3}) (?<digits>(?:\d ){3}\d))(?:[^\p{L}\d]|$)";
    SPACED_NOW = r"[–—-]\s*(?<part>(?:\p{L} ){2,}\p{L})(?:\P{L}|$)";
    NOW = r"(?i)^(?:present|current|now|today)$";
}

fn month_of(word: &str) -> Option<usize> {
    let name = plain(word);
    let name = name.strip_suffix('.').unwrap_or(&name);
    if ENGLISH_LIKE.is_match(name) && word.starts_with(is_capital) {
        return None;
    }
    let english = || {
        let start = ENGLISH_MONTH.is_match(name).then(|| &name[..3])?;
        "janfebmaraprmayjunjulaugsepoctnovdec".find(start).map(|at| at / 3)
    };
    OTHERS
        .iter()
        .position(|names| names.split(' ').any(|other| plain(other) == name))
        .or_else(english)
        .map(|at| at + 1)
}

fn dated(year: &str, month: Option<usize>) -> Option<String> {
    month
        .filter(|month| (1..=12).contains(month))
        .map(|month| format!("{year}-{month:02}"))
}

/// "Jan 2020", "01/2020", "15 Jan 2020", "2021年2月" as 2020-01, and a year alone as the year.
fn iso_date(raw: &str) -> Option<String> {
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    // "fev. de 2021", "marzo de 2018": Portuguese and Spanish put "de" in.
    let text = WITH_DE.replace(&text, "$1 $2");
    if YEAR_ALONE.is_match(&text) {
        return Some(text.into_owned());
    }
    let parts = |pattern: &LazyLock<Regex>| pattern.captures(&text);
    if let Some(named) = parts(&MONTH_NAMED).or_else(|| parts(&DAY_BETWEEN)) {
        return dated(&named[2], month_of(&named[1]));
    }
    // 15/03/2020 or 03/15/2020: the month when one number cannot be a month, else the year alone, because Europe writes
    // the day first and the US the month.
    if let Some(full) = parts(&WITH_DAY) {
        let [first, second] = [1, 2].map(|at| full[at].parse().unwrap_or(0));
        let month = if first > 12 {
            second
        } else if second > 12 {
            first
        } else {
            0
        };
        return dated(&full[3], Some(month)).or_else(|| Some(full[3].to_owned()));
    }
    if let Some(numbers) = parts(&MONTH_FIRST) {
        return dated(&numbers[2], numbers[1].parse().ok());
    }
    let numbers = parts(&EASTERN).or_else(|| parts(&YEAR_FIRST))?;
    dated(&numbers[1], numbers[2].parse().ok())
}

fn trim_end(text: &str) -> &str {
    text.trim_end_matches(|one: char| one.is_whitespace() || "(|,•·/–—-".contains(one))
        .trim()
}

fn trim_start(text: &str) -> &str {
    text.trim_start_matches(|one: char| one.is_whitespace() || ")|,·–—-".contains(one))
        .trim()
}

/// The dates in a line, with the text before and after them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Dates<'a> {
    pub before: &'a str,
    pub after: &'a str,
    pub start: Option<String>,
    pub end: Option<String>,
}

impl Dates<'_> {
    pub fn alone(&self) -> bool {
        self.before.is_empty() && self.after.is_empty()
    }
}

/// A range of dates in a line: "Engineer Feb 2022 – Present".
pub(super) fn dates(line: &str) -> Option<Dates<'_>> {
    let found = RANGE.captures(line)?;
    let start = found.name("start").or(found.name("english"))?;
    let end = found.name("end")?;
    // "Set 2019 – 2020": a word, not September; the range starts at the year.
    let word = FIRST_WORD.captures(start.as_str());
    let word = word.filter(|word| ENGLISH_LIKE.is_match(&word[1]) && word[1].starts_with(is_capital));
    let from = start.start() + word.map_or(0, |word| word[0].len());
    let rest = &line[end.end()..];
    // The start of a word, not a date: "2019 – Presentation Lead", "– Nowak".
    let letter = |one: char| one.is_ascii_alphabetic();
    if end.as_str().starts_with(letter) && rest.starts_with(|one: char| one.is_ascii_lowercase()) {
        return None;
    }
    let after = trim_start(rest);
    Some(Dates {
        before: trim_end(&line[..from]),
        after: if LENGTH.is_match(after) { "" } else { after },
        start: iso_date(&line[from..start.end()]),
        end: if STILL.is_match(end.as_str()) {
            None
        } else {
            iso_date(end.as_str())
        },
    })
}

/// A single year in a line: "Until 2019", "2019BSc …".
pub(super) fn year(line: &str) -> Option<Dates<'_>> {
    let found = YEAR.captures(line)?;
    let (whole, year) = (found.get(0)?, found.get(1)?);
    let before = &line[..whole.start()];
    Some(Dates {
        before: before
            .trim_end_matches(|one: char| one.is_whitespace() || "(|,–—-".contains(one))
            .trim(),
        after: trim_start(&line[year.end()..]),
        start: None,
        end: Some(year.as_str().to_owned()),
    })
}

/// A month and year at the end of a line, with the text before it: "Safe Pass, May 2024".
pub(super) fn last_month(line: &str) -> Option<(&str, String)> {
    let found = TRAILING.captures(line)?;
    Some((trim_end(found.name("rest")?.as_str()), iso_date(&found["when"])?))
}

/// A job still held, printed with its start only: "Senior Engineer Feb 2021". A short line, not a sentence.
pub(super) fn since(line: &str) -> Option<Dates<'_>> {
    if line.split(' ').count() > 8 || line.ends_with(['.', ';', '!', '?']) {
        return None;
    }
    let lead = LEADING.captures(line);
    let leads = lead.is_some();
    let found = lead.or_else(|| TRAILING.captures(line))?;
    let start = Some(iso_date(&found["when"])?);
    let rest = found.name("rest").map_or("", |rest| rest.as_str());
    // Not "Grew revenue in Mar 2020".
    if !rest.is_empty() && !HEADED.is_match(trim_end(rest)) {
        return None;
    }
    let (before, after) = if leads {
        ("", trim_start(rest))
    } else {
        (trim_end(rest), "")
    };
    Some(Dates {
        before,
        after,
        start,
        end: None,
    })
}

/// Lines with a range that wrapped ("Account Executive Mar 2018 – Jan" / "2021") joined back.
pub(super) fn unwrapped(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        if END.is_match(&line)
            && let Some(last) = out
                .last_mut()
                .filter(|last| CUT_RANGE.is_match(last) && dates(last).is_none())
        {
            let joined = format!("{last} {line}");
            if dates(&joined).is_some() {
                *last = joined;
                continue;
            }
        }
        out.push(line);
    }
    out
}

/// Dates the PDF spaced out: "F E B 2 0 2 1 – P R E S E N T".
pub(super) fn unspaced(line: &str) -> String {
    let line = rewritten(line, &SPACED_MONTH, |found| {
        let month = found["letters"].replace(' ', "");
        ENGLISH_MONTH
            .is_match(&month)
            .then(|| format!("{month} {}", found["digits"].replace(' ', "")))
    });
    rewritten(&line, &SPACED_NOW, |found| {
        Some(found["part"].replace(' ', "")).filter(|word| NOW.is_match(word))
    })
}

/// A text with the `part` of each match written in another way. What stands around that part may belong to the next one.
fn rewritten(text: &str, pattern: &Regex, change: impl Fn(&Captures) -> Option<String>) -> String {
    let (mut out, mut from) = (String::new(), 0);
    while let Some(found) = pattern.captures_at(text, from) {
        let Some(part) = found.name("part") else { break };
        out += &text[from..part.start()];
        out += change(&found).as_deref().unwrap_or(part.as_str());
        from = part.end();
    }
    out + &text[from..]
}
