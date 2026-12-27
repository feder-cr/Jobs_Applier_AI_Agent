//! What the pages about the resume say of it: months, rows, places, and what a change was.
use contract::{ResumeChange, ResumeDocument, TailoredState};
use resume::{Kind, Language, place, short_url, word_changes};
use rules::resume_form::{Change, List, SECTIONS, kind_of};
use rules::words::plural;
use ui::Mark;

/// Its months as this site writes them, and what else people call them, without accents: in English, German, Spanish,
/// French, Italian, Portuguese and Dutch.
const MONTHS: [(&str, &str); 12] = [
    (
        "January",
        "jan ene enero gen gennaio janeiro janner januar januari janv janvier",
    ),
    (
        "February",
        "feb febbraio febrero februar februari fev fevereiro fevr fevrier",
    ),
    ("March", "mar maart marco mars marz marzo mrt mrz"),
    ("April", "apr abr abril aprile avr avril"),
    ("May", "mag maggio mai maio mayo mei"),
    ("June", "jun giu giugno juin junho juni junio"),
    ("July", "jul juil juillet julho juli julio lug luglio"),
    ("August", "aug ago agosto aout augustus"),
    (
        "September",
        "sep sept septembre septiembre set setembro setiembre settembre",
    ),
    ("October", "oct octobre octubre okt oktober ott ottobre out outubro"),
    ("November", "nov novembre noviembre novembro"),
    ("December", "dec decembre dez dezember dezembro dic dicembre diciembre"),
];

/// "It goes on", in the same languages.
const STILL: &str = "present presente current now today ongoing heute jetzt actualidad atualidade hoy hoje oggi heden";

/// Small letters without the accents that months have.
fn plain(word: &str) -> String {
    let bare = |letter| match letter {
        'á' | 'ä' | 'à' => 'a',
        'é' | 'è' | 'ê' => 'e',
        'û' | 'ú' | 'ü' => 'u',
        'ç' => 'c',
        other => other,
    };
    word.to_lowercase().chars().map(bare).collect()
}

/// Whether it says that something goes on.
pub fn goes_on(typed: &str) -> bool {
    let typed = plain(typed.trim());
    STILL.split(' ').any(|word| word == typed)
}

/// A month or a year as people type it, the way a resume keeps it: "Mar 2022", "03/2022" and "15 March 2022" are
/// 2022-03, and 2022 is the year alone. None for anything else.
pub fn month_in(typed: &str) -> Option<String> {
    let typed = plain(typed).replace(['年', '년'], "-").replace(['月', '월'], " ");
    let parts = typed.split(|letter: char| !letter.is_alphanumeric());
    // "marzo de 2018"
    let parts: Vec<_> = parts.filter(|part| !part.is_empty() && *part != "de").collect();
    let year =
        |part: &str| part.len() == 4 && part.starts_with(['1', '2']) && part.bytes().all(|one| one.is_ascii_digit());
    let small = |part: &str, most: u32| match part.parse() {
        Ok(number) if part.len() <= 2 && (1..=most).contains(&number) => Some(number),
        _ => None,
    };
    let named = |word: &str| {
        let is_it =
            |(name, others): &(&str, &str)| name.to_lowercase() == word || others.split(' ').any(|one| one == word);
        (1..)
            .zip(&MONTHS)
            .find(|(_, names)| is_it(names))
            .map(|(number, _)| number)
    };
    let (year, month) = match parts[..] {
        [alone] if year(alone) => return Some(alone.to_owned()),
        [month, of] if year(of) => (of, small(month, 12).or_else(|| named(month))?),
        [of, month] | [of, month, _] if year(of) => (of, small(month, 12)?),
        [a, b, of] if year(of) => match (named(a), named(b)) {
            (Some(month), _) => (of, small(b, 31).map(|_| month)?),
            (_, Some(month)) => (of, small(a, 31).map(|_| month)?),
            // Europe writes the day first and the US the month: the month where one of them cannot be one.
            _ => match (small(a, 31)?, small(b, 31)?) {
                (day, month) | (month, day) if day > 12 && month <= 12 => (of, month),
                _ => return Some(of.to_owned()),
            },
        },
        _ => return None,
    };
    Some(format!("{year}-{month:02}"))
}

/// "2022-03" as "March 2022". What is no month stays as it is.
pub fn month_words(kept: &str) -> String {
    let named = kept.split_once('-').and_then(|(year, month)| {
        let at = month.parse::<usize>().ok()?.checked_sub(1)?;
        Some(format!("{} {year}", MONTHS.get(at)?.0))
    });
    named.unwrap_or_else(|| kept.to_owned())
}

/// "June 2020 to February 2023", "March 2023 to today".
fn time_words(start: Option<&str>, end: Option<&str>) -> String {
    let said = |date: Option<&str>| date.filter(|date| !date.is_empty()).map(month_words);
    match (said(start), said(end)) {
        (Some(start), Some(end)) if start == end => start,
        (Some(start), end) => format!("{start} to {}", end.unwrap_or_else(|| "today".into())),
        (None, end) => end.unwrap_or_default(),
    }
}

fn joined(parts: &[&str], between: &str) -> String {
    let parts: Vec<_> = parts.iter().copied().filter(|part| !part.is_empty()).collect();
    parts.join(between)
}

/// An entry on one line, for when it is folded: its name, and what belongs to it.
pub fn row_words(list: List, document: &ResumeDocument, at: usize) -> (String, String) {
    let [name, mut more] = list.says(document, at).unwrap_or_default();
    match list {
        List::Work => {
            if let Some(job) = document.work.get(at) {
                let time = time_words(job.start_date.as_deref(), job.end_date.as_deref());
                more = joined(&[&job.name, &time], ", ");
            }
        }
        List::Education => {
            if let Some(school) = document.education.get(at) {
                let time = time_words(school.start_date.as_deref(), school.end_date.as_deref());
                let place = Some(&school.institution).filter(|place| **place != name);
                more = joined(&[place.map_or("", String::as_str), &time], ", ");
            }
        }
        List::Certificates => {
            if let Some(one) = document.certificates.get(at) {
                let time = time_words(None, one.date.as_deref());
                more = joined(&[one.issuer.as_deref().unwrap_or_default(), &time], ", ");
            }
        }
        List::Skills | List::Projects | List::Languages => {}
    }
    let name = if name.is_empty() {
        "Nothing written yet".into()
    } else {
        name
    };
    (name, more)
}

/// A whole list on one line: "Italian, English, German", "8 in two groups".
pub fn list_words(list: List, document: &ResumeDocument) -> String {
    let nothing = || "Nothing yet".to_owned();
    if list == List::Skills {
        let groups = document.skills.iter().filter(|group| !group.keywords.is_empty());
        let (count, skills) = groups.fold((0, 0), |(count, skills), group| {
            (count + 1, skills + group.keywords.len())
        });
        return match count {
            0 => nothing(),
            1 => skills.to_string(),
            _ => format!("{skills} in {} groups", small_number(count)),
        };
    }
    let names = (0..list.len(document)).filter_map(|at| list.says(document, at));
    let names: Vec<_> = names.map(|[name, _]| name).filter(|name| !name.is_empty()).collect();
    if names.is_empty() { nothing() } else { names.join(", ") }
}

/// Where they live and the addresses they give, on one line.
pub fn place_and_links(document: &ResumeDocument) -> String {
    let basics = &document.basics;
    let urls = basics.url.iter().chain(basics.profiles.iter().map(|link| &link.url));
    let mut parts = vec![place(&basics.location, Language::En)];
    parts.extend(urls.map(|url| short_url(url).to_owned()));
    let words = joined(&parts.iter().map(String::as_str).collect::<Vec<_>>(), ", ");
    if words.is_empty() { "Nothing yet".into() } else { words }
}

fn small_number(number: usize) -> String {
    const SMALL: [&str; 9] = ["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    let small = number.checked_sub(2).and_then(|at| SMALL.get(at));
    small.map_or_else(|| number.to_string(), |word| (*word).to_owned())
}

/// The name of a list, as a title over it.
pub const fn list_name(list: List) -> &'static str {
    match list {
        List::Work => "Work",
        List::Education => "Education",
        List::Projects => "Projects",
        List::Skills => "Skills",
        List::Certificates => "Certificates",
        List::Languages => "Languages",
    }
}

/// The name of a field where this page has a shorter one than the rules.
pub fn field_name(name: &str, label: &'static str) -> &'static str {
    match name {
        "position" => "Job",
        _ => label,
    }
}

/// "first point", and "last point" for the last of several.
fn point_words(at: usize, of: usize) -> String {
    const NTH: [&str; 10] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
    ];
    if at > 0 && at + 1 == of {
        return "last point".into();
    }
    NTH.get(at)
        .map_or_else(|| format!("point {}", at + 1), |nth| format!("{nth} point"))
}

/// Where a path leads, in the words of this page: "Marlin Freight, third point".
pub fn place_of(document: &ResumeDocument, path: &str) -> String {
    let parts: Vec<_> = path.split('.').collect();
    if let ["basics", rest @ ..] = &parts[..] {
        return match rest.first() {
            Some(&"summary") => "In two sentences",
            Some(&"label") => "What you do",
            Some(&"location") => "Place",
            Some(&"url" | &"profiles") => "Links",
            _ => "You",
        }
        .into();
    }
    let Some(section) = SECTIONS.iter().find(|section| section.list.as_str() == parts[0]) else {
        return String::new();
    };
    let title = list_name(section.list);
    let at = parts.get(1).and_then(|at| at.parse::<usize>().ok());
    let Some(at) = at.filter(|at| *at < section.list.len(document)) else {
        return title.into();
    };
    let line = parts
        .get(2)
        .and_then(|name| section.lines.iter().find(|line| line.name == *name));
    let line = line.map(|line| field_name(line.name, line.label).to_lowercase());
    let Some(job) = document.work.get(at).filter(|_| section.list == List::Work) else {
        let [name, _] = section.list.says(document, at).unwrap_or_default();
        return joined(&[title, &name], ", ");
    };
    let company = [&job.name, &job.position].into_iter().find(|name| !name.is_empty());
    let what = match (&parts[2..], line) {
        (["highlights", point], _) => point
            .parse()
            .map_or_else(|_| String::new(), |at| point_words(at, job.highlights.len())),
        (["highlights"], _) => "the points".into(),
        (_, line) => line.unwrap_or_default(),
    };
    joined(&[company.map_or("A job", String::as_str), &what], ", ")
}

/// One change as it is shown: what was, and what is, in pieces of which some are marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// Beside its place: "Left out". Empty for other words.
    pub kind: &'static str,
    pub was: Vec<Marked>,
    pub now: Vec<Marked>,
    /// The lines in their new order, each with the place it had when that was another one.
    pub order: Vec<(String, Option<usize>)>,
}

/// Some words, and whether they are the ones that differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marked {
    pub text: String,
    pub is_on: bool,
}

fn whole(text: Option<&str>) -> Vec<Marked> {
    let text = text.filter(|text| !text.is_empty()).map(str::to_owned);
    text.map(|text| Marked { text, is_on: true }).into_iter().collect()
}

pub fn shown(change: &ResumeChange) -> Shown {
    let (before, after) = (change.before.as_deref(), change.after.as_deref());
    let kind = kind_of(change);
    let mut shown = Shown {
        kind: match kind {
            Change::Words => "",
            Change::New => "New",
            Change::LeftOut => "Left out",
            Change::Order => "Another order",
        },
        was: Vec::new(),
        now: Vec::new(),
        order: Vec::new(),
    };
    if kind == Change::Order {
        let old: Vec<_> = before.unwrap_or_default().split('\n').collect();
        let lines = after.unwrap_or_default().split('\n').enumerate();
        shown.order = lines
            .map(|(at, line)| {
                let was = old.iter().position(|one| *one == line).filter(|was| *was != at);
                (line.to_owned(), was.map(|was| was + 1))
            })
            .collect();
        return shown;
    }
    if kind != Change::Words {
        (shown.was, shown.now) = (whole(before), whole(after));
        return shown;
    }
    let pieces = word_changes(before, after);
    let letters = |text: &str| text.chars().count();
    let same: usize = pieces
        .iter()
        .filter(|piece| piece.kind == Kind::Same)
        .map(|piece| letters(&piece.text))
        .sum();
    // With little in common, marking each new word would mark them all.
    let is_other = same * 3 < letters(after.unwrap_or_default());
    let side = |other: Kind| {
        let mine = pieces.iter().filter(|piece| piece.kind != other);
        mine.map(|piece| Marked {
            is_on: piece.kind != Kind::Same && !is_other,
            text: piece.text.clone(),
        })
        .collect()
    };
    (shown.was, shown.now) = (side(Kind::Added), side(Kind::Removed));
    shown
}

/// How far a person is with a version for one job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Yes {
    /// It waits for theirs.
    Waits,
    /// They said it, and changed something since.
    Changed,
    Given,
}

impl Yes {
    pub fn of(state: TailoredState) -> Self {
        match state {
            TailoredState::Proposed => Self::Waits,
            TailoredState::Approved => Self::Given,
        }
    }

    pub const fn words(self) -> &'static str {
        match self {
            Self::Waits => "Waits for your yes",
            Self::Changed => "Changed since you approved it",
            Self::Given => "Approved",
        }
    }

    pub const fn mark(self) -> Mark {
        if matches!(self, Self::Given) {
            Mark::Sent
        } else {
            Mark::Turn
        }
    }
}

/// What the button of a version does, with the number in it.
pub fn approve_words(taken: usize) -> String {
    match taken {
        0 => "Approve it".into(),
        _ => format!("Approve {}", changes_words(taken)),
    }
}

/// "5 changes"
pub fn changes_words(count: usize) -> String {
    plural(i64::try_from(count).unwrap_or(i64::MAX), "change")
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{School, Skill, Work};
    use resume::samples::{engineer, nurse};

    #[test]
    fn a_month_is_read_in_the_ways_people_write_it() {
        for typed in [
            "Mar 2022",
            "march 2022",
            "3/2022",
            "03/2022",
            "03.2022",
            "2022-03",
            "2022-03-15",
            " 15 Mar 2022 ",
            "March 15, 2022",
            "15/03/2022",
            "03/15/2022",
            "März 2022",
            "mars 2022",
            "marzo de 2022",
            "2022年3月",
        ] {
            assert_eq!(month_in(typed).as_deref(), Some("2022-03"), "{typed}");
        }
        for typed in ["2022", "03/04/2022"] {
            assert_eq!(month_in(typed).as_deref(), Some("2022"), "{typed}");
        }
        for typed in [
            "",
            "Mar",
            "Mar 22",
            "13/2022",
            "00/2022",
            "32 Mar 2022",
            "3022",
            "Today",
            "2022 Berlin",
            "2020 - 2021",
        ] {
            assert_eq!(month_in(typed), None, "{typed}");
        }
    }

    #[test]
    fn what_is_shown_of_a_month_is_read_as_the_same_month() {
        for month in 1..=12 {
            let kept = format!("2019-{month:02}");
            assert_eq!(month_in(&month_words(&kept)), Some(kept));
        }
        assert_eq!(month_words("2019"), "2019");
        assert_eq!(month_words("2019-13"), "2019-13");
        assert!(goes_on(" Today ") && goes_on("Present") && !goes_on("2022"));
    }

    #[test]
    fn a_folded_entry_says_what_it_is_and_when_it_was() {
        let mut document = ResumeDocument {
            work: vec![Work {
                name: "Tidepool Software".into(),
                position: "Software Engineer".into(),
                start_date: Some("2020-06".into()),
                end_date: Some("2023-02".into()),
                ..Work::default()
            }],
            education: vec![School {
                institution: "Example University".into(),
                start_date: Some("2018".into()),
                ..School::default()
            }],
            ..ResumeDocument::default()
        };
        let row = |list, at| row_words(list, &document, at);
        let more = "Tidepool Software, June 2020 to February 2023";
        assert_eq!(row(List::Work, 0), ("Software Engineer".into(), more.into()));
        assert_eq!(
            row(List::Education, 0),
            ("Example University".into(), "2018 to today".into())
        );
        document.work = vec![Work::default()];
        assert_eq!(
            row_words(List::Work, &document, 0),
            ("Nothing written yet".into(), String::new())
        );
    }

    #[test]
    fn a_folded_list_says_what_is_in_it() {
        let mut document = ResumeDocument::default();
        assert_eq!(list_words(List::Languages, &document), "Nothing yet");
        assert_eq!(place_and_links(&document), "Nothing yet");
        let group = |count| Skill {
            name: "Tools".into(),
            keywords: vec!["Go".into(); count],
        };
        document.skills = vec![group(3), group(0)];
        assert_eq!(list_words(List::Skills, &document), "3");
        document.skills = vec![group(3), group(5)];
        assert_eq!(list_words(List::Skills, &document), "8 in two groups");
        assert_eq!(small_number(11), "11");
    }

    #[test]
    fn a_change_says_where_it_is() {
        let document = nurse();
        let company = &document.work[0].name;
        let last = document.work[0].highlights.len() - 1;
        for (path, words) in [
            ("basics.label", "What you do".to_owned()),
            ("basics.name", "You".into()),
            ("work.0.highlights.0", format!("{company}, first point")),
            (&format!("work.0.highlights.{last}"), format!("{company}, last point")),
            ("work.0.highlights", format!("{company}, the points")),
            ("work.0.position", format!("{company}, job")),
            ("work", "Work".into()),
            ("work.99", "Work".into()),
            ("skills", "Skills".into()),
        ] {
            assert_eq!(place_of(&document, path), words, "{path}");
        }
        assert!(place_of(&engineer(), "education.0.area").starts_with("Education, "));
    }

    fn change(path: &str, before: Option<&str>, after: Option<&str>) -> ResumeChange {
        ResumeChange {
            path: path.into(),
            before: before.map(Into::into),
            after: after.map(Into::into),
        }
    }

    fn on(marked: &[Marked]) -> Vec<&str> {
        marked
            .iter()
            .filter(|piece| piece.is_on)
            .map(|piece| piece.text.trim())
            .collect()
    }

    #[test]
    fn a_change_marks_the_words_that_differ_and_only_them() {
        let words = shown(&change(
            "work.0.highlights.0",
            Some("Worked on the booking system in Python."),
            Some("Built and ran the booking system in Python."),
        ));
        assert_eq!(
            (on(&words.was), on(&words.now)),
            (vec!["Worked on"], vec!["Built and ran"])
        );
        assert_eq!(words.kind, "");
        let other = shown(&change("basics.label", Some("Nurse"), Some("Head of care")));
        assert_eq!((on(&other.was), on(&other.now)), (vec![], vec![]));
        assert_eq!(
            other.now.iter().map(|piece| &*piece.text).collect::<String>(),
            "Head of care"
        );
    }

    #[test]
    fn what_was_left_out_what_is_new_and_another_order_say_so() {
        let gone = shown(&change("work.0.highlights.4", Some("Looked after two interns."), None));
        assert_eq!(
            (gone.kind, on(&gone.was), gone.now.len()),
            ("Left out", vec!["Looked after two interns."], 0)
        );
        let new = shown(&change("work.0.highlights.1", None, Some("Wrote it.")));
        assert_eq!((new.kind, new.was.len(), on(&new.now)), ("New", 0, vec!["Wrote it."]));
        let order = shown(&change("work.0.highlights", Some("a\nb\nc"), Some("b\na\nc")));
        assert_eq!(order.kind, "Another order");
        assert_eq!(
            order.order,
            [("b".into(), Some(2)), ("a".into(), Some(1)), ("c".into(), None)]
        );
    }

    #[test]
    fn the_button_says_how_many_changes_it_approves() {
        assert_eq!(approve_words(4), "Approve 4 changes");
        assert_eq!(approve_words(1), "Approve 1 change");
        assert_eq!(approve_words(0), "Approve it");
    }
}
