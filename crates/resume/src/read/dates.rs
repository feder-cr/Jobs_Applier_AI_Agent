//! Dates as resumes write them, in the languages people send.

use super::places::is_place;
use super::plain;
use crate::letters::is_capital;
use crate::pattern::patterns;
use regex::{Captures, Regex};
use std::sync::LazyLock;

const ENGLISH: &str = "jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?";

/// Months in German, Spanish, French, Italian, Portuguese and Dutch, in their order.
const OTHERS: [&str; 12] = [
    "ene enero gen gennaio jan janeiro jänner jän januar januari janv janvier",
    "febbraio febrero februar februari fev fevereiro fevr fév févr fevrier février",
    "maart mar marco março mars marz märz marzo mrt mrz mär",
    "abr abril aprile avr avril",
    "mag maggio mai maio mayo mei",
    "giu giugno juin junho juni junio",
    "juil juillet julho juli julio lug luglio",
    "ago agosto aout août augustus",
    "septembre septiembre set sett setembro setiembre settembre",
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

const YEAR_OF_FOUR: &str = r"(?:1[89]|20)\d{2}";
const DAY_AND_YEAR: &str =
    r"(?:\d{1,2}[/.-]){0,2}(?:1[89]|20)\d{2}(?:-\d{2}|[/.](?:0[1-9]|1[0-2])\b|\s*[年년]\s*\d{1,2}\s*[月월])?";
/// "Present" in the ways and languages people write it, with the small words before it: "ad oggi", "até o momento".
const OPEN: &str = r"(?:(?:till?|until|to|the|ad?|al|à|bis|hasta|até|tot|la|le|il|o|ce)\s+){0,2}(?:present(?:e|\s+day)?|pr[eé]sent|current(?:ly)?|now|today|ongoing|date|heute|jetzt|dato|aktuell|laufend|derzeit|aujourd.?hui|jour|en\s+cours|actuel(?:lement)?|maintenant|actual(?:idad|mente)?|hoy|fecha(?:\s+actual)?|momento(?:\s+a[ct]+ual)?|en\s+curso|atual(?:idade|mente)?|hoje|data\s+atual|em\s+(?:curso|andamento)|oggi|in\s+corso|attual(?:e|mente)|heden|nu|vandaag)\>|現在|至今|현재";
/// Between two dates: a dash, an arrow, or "to" in those languages.
const UNTIL: &str = r"(?:\s*(?:[–—−→~-]+|to|bis)\s*|\s+(?:till?|until|through|bis\s+zum|à|au|a[dlo]?|até|hasta(?:\s+el)?|fino\s+ad?l?|tot(?:\s+en\s+met)?|t/m)\s+|\s+jusqu.{1,2}(?:à|en|au)\s+)";
/// The words before a date from which something goes on until today.
const SINCE: &str = r"(?:since|seit|depuis|desde|dal?|sinds|vanaf)(?:\s+(?:dem|le|el|o))?";
/// How long it was, as profiles print it behind the dates: "4 yrs 11 mos", "5 ans 4 mois", "less than a year".
pub(super) const SPAN: &str = r"(?:(?:less than a|weniger als ein|moins d.un|menos de una?|menos de um|meno di un|minder dan een) \p{L}+|\d+\s*(?:yrs?|years?|jahre?|ans?|años?|anos?|ann[oi]|jaar)(?:\s*\d+\s*(?:mos?|months?|monate?|mois|mes(?:es)?|m[eê]s|mes[ei]|maand(?:en)?))?|\d+\s*(?:mos?|months?|monate?|mois|mes(?:es)?|m[eê]s|mes[ei]|maand(?:en)?))";

/// What can stand before a year in the place of a month: "Fall 2019 – Spring 2021", "Q1 2019 – Q3 2021".
const PART_OF_YEAR: &str = "(?:spring|summer|autumn|fall|winter|sommer|été|verano|verão|estate|zomer|q[1-4])";

/// "15 March 2019", "March 15, 2019", "marzo de 2019", "Jan '21", "Jun-2019", "mar/2019": what stands around the names of months.
fn named(months: &str) -> String {
    let day = r"\d{1,2}(?:st|nd|rd|th|er|º|\.)?,?\s+(?:de\s+)?";
    format!(r"(?:{day})?(?:{months})\.?,?(?:(?:[/-]|\s+(?:{day})?(?:del?\s+)?){DAY_AND_YEAR}|\s*['’‘`´]\d{{2}})")
}

/// A date on its own or in a range.
static WHEN: LazyLock<String> =
    LazyLock::new(|| format!("(?:{}|{DAY_AND_YEAR})", named(&format!("{ENGLISH}|{}", *SPELLED))));
/// Years of two digits, which only a range makes a date: "Jan 19 – Mar 21", "01/19 – 03/21".
static SHORT: LazyLock<String> = LazyLock::new(|| {
    format!(
        r"(?:(?:{ENGLISH}|{})(?:[/-]|\.?\s+)|(?:0[1-9]|1[0-2])/)\d{{2}}\b",
        *SPELLED
    )
});
static MONTH_YEAR: LazyLock<String> = LazyLock::new(|| {
    format!(
        r"(?:{}|\d{{1,2}}/{YEAR_OF_FOUR}|{YEAR_OF_FOUR}-\d{{2}})",
        named(&format!("{ENGLISH}|{}", *SPELLED))
    )
});

patterns! {
    ENGLISH_MONTH = format!("(?i)^(?:{ENGLISH})$");
    /// Months that are English words too: only in lower case, as those languages print them ("set 2018").
    ENGLISH_LIKE = r"(?i)^(?:set|out|gen)$";
    YEAR_ALONE = r"^[12]\d{3}$";
    EASTERN = r"^(\d{4})\s*[年년]\s*(\d{1,2})\s*[月월]$";
    MONTH_NAMED = r"(?i)^(?:\d{1,2}[^ \d]{0,3} (?:de )?)?(\p{L}+)\.?,?(?: \d{1,2}[^ \d]{0,3})?(?: del?)?[ /-]?['’‘`´]?([12]\d{3}|\d{2})$";
    WITH_DAY = r"^(\d{1,2})[/.-](\d{1,2})[/.-]([12]\d{3})$";
    MONTH_FIRST = r"^(\d{1,2})[/.-]([12]\d{3}|\d{2})$";
    YEAR_FIRST = r"^([12]\d{3})[/.-](\d{1,2})(?:-\d{1,2})?$";
    /// The names of months in other languages count only as whole words: "gen" is none in "Kaugen 2019".
    RANGE = format!(
        r"(?i)(?:(?:^|[^a-zà-ÿ])(?<start>{}|{})|(?<english>{}|{DAY_AND_YEAR})){UNTIL}(?:{PART_OF_YEAR}\s+)?(?<end>{}|{}|{OPEN})",
        named(&SPELLED), *SHORT, named(ENGLISH), *WHEN, *SHORT
    );
    /// "June – August 2023", "avril à juin 2023".
    IN_ONE_YEAR = format!(
        r"(?i)(?:^|\P{{L}})(?<start>(?:{ENGLISH}|{})\.?){UNTIL}(?<end>{})",
        *SPELLED, named(&format!("{ENGLISH}|{}", *SPELLED))
    );
    /// "2018–21", but not "2014 – 92%", a year and a grade.
    SHORT_RANGE = format!(r"(?:^|\D)(?<start>{YEAR_OF_FOUR})\s*[–-]\s*(?<end>\d{{2}})(?:[^\d%]|$)");
    ONE_YEAR = format!(r"(?i)^(?<rest>.+?)\s*[|(]\s*(?:{PART_OF_YEAR}\s+)?(?<year>{YEAR_OF_FOUR})\)?$");
    STILL = format!("(?i)^(?:{OPEN})$");
    FROM_NOW_ON = format!(r"(?i)(?:^|[\s(|,]){SINCE}\s+(?<when>{})(?:\P{{L}}|$)", *WHEN);
    /// "03/2021 –" and no more, or a title behind it: the end is left open.
    LEFT_OPEN = format!(r"(?i)(?:^|[\s(|,])(?<when>{})\s*[–—-]\s*\)?$|^(?<month>{})\s*[–—-]\s+\p{{L}}", *WHEN, *MONTH_YEAR);
    /// What stands before a range and belongs to it: "From", "Dal", "Duration:".
    FROM = format!(r"(?i)(?:^|\s)(?:{SINCE}|from|between|von|vom|de|du|del|van|entre|{PART_OF_YEAR})$|^(?:duration|period|tenure|dates?|zeitraum|dauer|p[eé]riode|durée|per[ií]odo|duraci[oó]n|duração|fechas?|datas?|durata|looptijd)$");
    LENGTH = format!(r"(?i)^[·•(]?\s*{SPAN}\)?$");
    FIRST_WORD = r"^(\p{L}+)[.,]?\s+";
    YEAR = r"(?i)\s*(?:until\s+|to\s+|class of\s+)?((?:1[89]|20)\d{2})(?:[^\d]|$)";
    LEADING = format!(r"(?i)^(?<when>{})(?:\s+(?<rest>.*))?$", *MONTH_YEAR);
    TRAILING = format!(r"(?i)^(?<rest>.*?)(?:\s\(?|\()(?<when>{})\)?$", *MONTH_YEAR);
    EXPECTED = r"(?i)(?:^|\s)\(?(?:expected|anticipated|graduat(?:ed|ion|ing)|completed|awarded|conferred|class of)(?:\s+(?:graduation|date|in))*:?$";
    /// Words of a title or company: each with a capital, small words aside.
    HEADED = r"^[\p{Lu}\d]\S*(\s+([\p{Lu}\d&|–—-]\S*|of|and|the|for|de|y|et|und))*$";
    /// A line that is only the end of a range: "2021", "Jan 2021", "Present".
    END = format!(r"(?i)^(?:{}|{OPEN})\.?$", *WHEN);
    /// The start of a range alone, and the rest of it.
    START = format!(r"(?i)^(?:{}|{})$", *WHEN, *SHORT);
    REST = format!(r"(?i)^[–—-](?:\s*(?:{}|{}|{OPEN}))?$", *WHEN, *SHORT);
    UNTIL_ALONE = r"^[–—-]$";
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
    let month = month.filter(|month| (1..=12).contains(month))?;
    // "'98" and "'21": nobody writes of work to come.
    let century = match year.len() {
        2 if year > "50" => "19",
        2 => "20",
        _ => "",
    };
    Some(format!("{century}{year}-{month:02}"))
}

/// "Jan 2020", "01/2020", "15 Jan 2020", "2021年2月" as 2020-01, and a year alone as the year.
fn iso_date(raw: &str) -> Option<String> {
    let text = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if YEAR_ALONE.is_match(&text) {
        return Some(text);
    }
    let parts = |pattern: &LazyLock<Regex>| pattern.captures(&text);
    if let Some(named) = parts(&MONTH_NAMED) {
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
    text.trim_end_matches(|one: char| one.is_whitespace() || "([|,:•·/–—-".contains(one))
        .trim()
}

fn trim_start(text: &str) -> &str {
    text.trim_start_matches(|one: char| one.is_whitespace() || ")]|,:•·–—-".contains(one))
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
    let ends_later = |found: &Captures| found["end"] > found["start"][2..] && &found["end"] > "12";
    let short = || SHORT_RANGE.captures(line).filter(ends_later);
    let found = RANGE
        .captures(line)
        .or_else(short)
        .or_else(|| IN_ONE_YEAR.captures(line))?;
    let start = found.name("start").or(found.name("english"))?;
    let end = found.name("end")?;
    // "Set 2019 – 2020": a word, not September; the range starts at the year.
    let word = FIRST_WORD.captures(start.as_str());
    let word = word.filter(|word| ENGLISH_LIKE.is_match(&word[1]) && word[1].starts_with(is_capital));
    let from = start.start() + word.map_or(0, |word| word[0].len());
    let before = trim_end(&line[..from]);
    let after = trim_start(&line[end.end()..]);
    let end = match end.as_str() {
        still if STILL.is_match(still) => None,
        // "1985–92" ends in the century it began in.
        year if year.len() == 2 => Some(format!("{}{year}", start.as_str().get(..2)?)),
        end => iso_date(end),
    };
    Some(Dates {
        before: trim_end(&before[..FROM.find(before).map_or(before.len(), |from| from.start())]),
        after: if LENGTH.is_match(after) { "" } else { after },
        // "June – August 2023" has the year of its end.
        start: iso_date(&line[from..start.end()]).or_else(|| {
            let month = month_of(start.as_str())?;
            dated(end.as_deref()?.get(..4)?, Some(month))
        }),
        end,
    })
}

/// Work that goes on, and says so: "seit 01/2021", "Realtor since 2019", "2021 –". Here a year is enough.
pub(super) fn from_then_on(line: &str) -> Option<Dates<'_>> {
    let found = FROM_NOW_ON.captures(line).or_else(|| LEFT_OPEN.captures(line))?;
    let when = found.name("when").or(found.name("month"))?;
    Some(Dates {
        before: trim_end(&line[..found.get(0)?.start()]),
        after: trim_start(&line[when.end()..]),
        start: Some(iso_date(when.as_str())?),
        end: None,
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

/// The month something ended in, alone or at the end of a line: "BSc Biology, May 2019", "Expected May 2026".
pub(super) fn ended(line: &str) -> Option<Dates<'_>> {
    let (before, end) = last_month(line).or_else(|| {
        let alone = LEADING.captures(line).filter(|found| found.name("rest").is_none())?;
        Some(("", iso_date(&alone["when"])?))
    })?;
    Some(Dates {
        before: trim_end(&before[..EXPECTED.find(before).map_or(before.len(), |word| word.start())]),
        end: Some(end),
        ..Dates::default()
    })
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

/// Work that began and ended in one year, and says no more of it: "Barista, Copper Kettle (2019)", "Lifeguard | Summer 2022".
pub(super) fn in_one_year(line: &str) -> Option<Dates<'_>> {
    let found = ONE_YEAR.captures(line)?;
    let year = Some(found["year"].to_owned());
    Some(Dates {
        before: trim_end(found.name("rest")?.as_str()),
        after: "",
        start: year.clone(),
        end: year,
    })
}

/// Lines that wrapped joined back: "Account Executive Mar 2018 – Jan" / "2021", in a narrow column also "04/2019" / "–" /
/// "heute" and "Columbus," / "OH".
pub(super) fn unwrapped(lines: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        let goes_on = |last: &String| {
            let joined = format!("{last} {line}");
            let is_half =
                CUT_RANGE.is_match(last) && END.is_match(&line) || START.is_match(last) && REST.is_match(&line);
            let is_range = || dates(last).is_none() && (UNTIL_ALONE.is_match(&line) || dates(&joined).is_some());
            is_half && is_range() || last.ends_with(',') && is_place(&joined)
        };
        match out.last_mut().filter(|last| goes_on(last)) {
            Some(last) => *last = format!("{last} {line}"),
            None => out.push(line),
        }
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
