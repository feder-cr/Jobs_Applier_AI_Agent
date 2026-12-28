//! The resume form apart from how it looks: its sections, and what a press or a key does to the document.
//!
//! A place in the document is a path, as in the contract: "work.0.position".

use contract::{Certificate, Project, ResumeChange, ResumeDocument, School, Skill, Spoken, WebProfile, Work, trimmed};
use resume::{period, texts};
use serde::Serialize;
use serde_json::Value;

/// The document, and the paths in it that follow their text when an entry moves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Editing {
    pub document: ResumeDocument,
    /// Guesses the person has not checked.
    pub unsure: Vec<String>,
    /// Entries that are unfolded: "work.0".
    pub open: Vec<String>,
    /// Dates as they were typed that nobody can read, with their paths. The document still has the ones from before.
    pub unread: Vec<(String, String)>,
}

/// The lists of a resume, each a section of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum List {
    Work,
    Education,
    Skills,
    Projects,
    Certificates,
    Languages,
}

#[derive(Debug, PartialEq)]
pub struct Section {
    pub list: List,
    pub title: &'static str,
    /// For the button: "Add a job".
    pub add: &'static str,
    pub max: usize,
    pub lines: &'static [Line],
}

/// One value of an entry, and the field for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    /// Kept as an empty text and never as null.
    pub required: bool,
    pub hint: Option<&'static str>,
    pub max: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Long,
    Month,
    /// A month that may still be to come: "Present" is an answer.
    MonthOrPresent,
}

const fn line(name: &'static str, label: &'static str) -> Line {
    Line {
        name,
        label,
        kind: Kind::Text,
        required: false,
        hint: None,
        max: 400,
    }
}

const fn required(name: &'static str, label: &'static str) -> Line {
    Line {
        required: true,
        ..line(name, label)
    }
}

const fn month(name: &'static str, label: &'static str) -> Line {
    Line {
        kind: Kind::Month,
        ..line(name, label)
    }
}

const START: Line = month("startDate", "From");
const END: Line = Line {
    kind: Kind::MonthOrPresent,
    hint: Some("Empty if it goes on."),
    ..line("endDate", "To")
};

pub static SECTIONS: [Section; 6] = [
    Section {
        list: List::Work,
        title: "Experience",
        add: "Add a job",
        max: 30,
        lines: &[
            required("position", "Job title"),
            required("name", "Company"),
            START,
            END,
            line("location", "Place"),
        ],
    },
    Section {
        list: List::Education,
        title: "Education",
        add: "Add a school",
        max: 15,
        lines: &[
            required("institution", "School"),
            line("studyType", "Degree"),
            line("area", "Subject"),
            line("score", "Grade"),
            START,
            END,
        ],
    },
    Section {
        list: List::Skills,
        title: "Skills",
        add: "Add a group of skills",
        max: 20,
        lines: &[Line {
            hint: Some("Like Languages or Tools. It may stay empty."),
            ..required("name", "Group")
        }],
    },
    Section {
        list: List::Projects,
        title: "Projects",
        add: "Add a project",
        max: 20,
        lines: &[
            required("name", "Name"),
            month("date", "Date"),
            line("url", "Link"),
            Line {
                kind: Kind::Long,
                max: 1000,
                ..line("description", "What it is")
            },
        ],
    },
    Section {
        list: List::Certificates,
        title: "Certificates",
        add: "Add a certificate",
        max: 20,
        lines: &[
            required("name", "Name"),
            line("issuer", "From whom"),
            month("date", "Date"),
        ],
    },
    Section {
        list: List::Languages,
        title: "Languages",
        add: "Add a language",
        max: 20,
        lines: &[required("language", "Language"), line("fluency", "How well")],
    },
];

/// The most the contract takes of each list inside an entry or in the contact details.
pub const MOST_POINTS: usize = 20;
pub const MOST_IN_POINT: usize = 1000;
pub const MOST_LINKS: usize = 6;

/// Where an entry of a list goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
}

fn joined(parts: &[&str], between: &str) -> String {
    let parts: Vec<_> = parts.iter().copied().filter(|part| !part.is_empty()).collect();
    parts.join(between)
}

fn json(value: &impl Serialize) -> Value {
    serde_json::to_value(value).expect("texts, and lists of them, are always JSON")
}

impl List {
    /// Its name in a path.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Education => "education",
            Self::Skills => "skills",
            Self::Projects => "projects",
            Self::Certificates => "certificates",
            Self::Languages => "languages",
        }
    }

    pub fn len(self, document: &ResumeDocument) -> usize {
        match self {
            Self::Work => document.work.len(),
            Self::Education => document.education.len(),
            Self::Skills => document.skills.len(),
            Self::Projects => document.projects.len(),
            Self::Certificates => document.certificates.len(),
            Self::Languages => document.languages.len(),
        }
    }

    /// A new entry. A job begins with one point to write in.
    fn blank(self) -> Value {
        match self {
            Self::Work => json(&Work {
                highlights: vec![String::new()],
                ..Work::default()
            }),
            Self::Education => json(&School::default()),
            Self::Skills => json(&Skill::default()),
            Self::Projects => json(&Project::default()),
            Self::Certificates => json(&Certificate::default()),
            Self::Languages => json(&Spoken::default()),
        }
    }

    /// An entry in two short lines, for when it is folded.
    pub fn says(self, document: &ResumeDocument, at: usize) -> Option<[String; 2]> {
        let or_empty = |text: &Option<String>| text.clone().unwrap_or_default();
        let time = |start: &Option<String>, end: &Option<String>| {
            period(start.as_deref(), end.as_deref(), contract::Language::En)
        };
        Some(match self {
            Self::Work => {
                let job = document.work.get(at)?;
                let time = time(&job.start_date, &job.end_date);
                [job.position.clone(), joined(&[&job.name, &time], ", ")]
            }
            Self::Education => {
                let school = document.education.get(at)?;
                let time = time(&school.start_date, &school.end_date);
                match joined(&[&or_empty(&school.study_type), &or_empty(&school.area)], " ") {
                    degree if degree.is_empty() => [school.institution.clone(), time],
                    degree => [degree, joined(&[&school.institution, &time], ", ")],
                }
            }
            Self::Skills => {
                let group = document.skills.get(at)?;
                let skills = group.keywords.join(", ");
                if group.name.is_empty() {
                    [skills, String::new()]
                } else {
                    [group.name.clone(), skills]
                }
            }
            Self::Projects => {
                let project = document.projects.get(at)?;
                [project.name.clone(), or_empty(&project.description)]
            }
            Self::Certificates => {
                let certificate = document.certificates.get(at)?;
                let more = joined(&[&or_empty(&certificate.issuer), &time(&None, &certificate.date)], ", ");
                [certificate.name.clone(), more]
            }
            Self::Languages => {
                let spoken = document.languages.get(at)?;
                [spoken.language.clone(), or_empty(&spoken.fluency)]
            }
        })
    }
}

fn pointer(path: &str) -> String {
    format!("/{}", path.replace('.', "/"))
}

/// The text at a path. None where there is none, or something other than a text.
pub fn text_at(document: &ResumeDocument, path: &str) -> Option<String> {
    json(document).pointer(&pointer(path))?.as_str().map(str::to_owned)
}

/// The document with something else at a path. Where the path leads nowhere, or the place takes no such value, it stays
/// as it is.
pub fn with_value(document: &ResumeDocument, path: &str, value: &impl Serialize) -> ResumeDocument {
    changed(document, path, |place| *place = json(value))
}

fn changed(document: &ResumeDocument, path: &str, change: impl FnOnce(&mut Value)) -> ResumeDocument {
    let mut all = json(document);
    if let Some(place) = all.pointer_mut(&pointer(path)) {
        change(place);
    }
    serde_json::from_value(all).unwrap_or_else(|_| document.clone())
}

/// What follows a path inside another: ".0.position" for "work" in "work.0.position".
fn inside<'a>(path: &'a str, outer: &str) -> Option<&'a str> {
    path.strip_prefix(outer).filter(|rest| rest.starts_with('.'))
}

impl Editing {
    /// Something written. What the person wrote themselves is no longer a guess.
    pub fn write(&mut self, path: &str, value: &impl Serialize) {
        self.document = with_value(&self.document, path, value);
        self.unread.retain(|(one, _)| one != path);
        self.check(path);
    }

    pub fn write_unread(&mut self, path: &str, text: String) {
        self.unread.retain(|(one, _)| one != path);
        self.unread.push((path.to_owned(), text));
    }

    pub fn unread_at(&self, path: &str) -> Option<&str> {
        let found = self.unread.iter().find(|(one, _)| one == path);
        found.map(|(_, text)| &text[..])
    }

    /// The person looked at it, and it is right.
    pub fn check(&mut self, path: &str) {
        self.unsure.retain(|one| one != path && inside(one, path).is_none());
    }

    /// An entry changes places with the one beside it. At the end of the list nothing happens.
    pub fn shift(&mut self, path: &str, at: usize, way: Way) {
        let mut sources = self.places(path);
        let first = match way {
            Way::Up => at.checked_sub(1),
            Way::Down => Some(at),
        };
        if let Some(first) = first.filter(|first| first + 1 < sources.len()) {
            sources.swap(first, first + 1);
            self.arrange(path, &sources);
        }
    }

    pub fn remove(&mut self, path: &str, at: usize) {
        let mut sources = self.places(path);
        sources.retain(|source| *source != at);
        self.arrange(path, &sources);
    }

    pub fn add(&mut self, list: List) {
        self.push(list.as_str(), list.blank());
    }

    pub fn add_link(&mut self) {
        self.push("basics.profiles", json(&link_of("")));
    }

    fn push(&mut self, path: &str, entry: Value) {
        self.open.push(format!("{path}.{}", self.places(path).len()));
        self.document = changed(&self.document, path, |list| {
            if let Value::Array(list) = list {
                list.push(entry);
            }
        });
    }

    fn places(&self, path: &str) -> Vec<usize> {
        let all = json(&self.document);
        let list = all.pointer(&pointer(path)).and_then(Value::as_array);
        (0..list.map_or(0, Vec::len)).collect()
    }

    /// A list with its entries in another order, or fewer of them: `sources` are the places they had.
    fn arrange(&mut self, path: &str, sources: &[usize]) {
        self.document = changed(&self.document, path, |list| {
            *list = sources.iter().filter_map(|&source| list.get(source).cloned()).collect();
        });
        let follows = |one: &mut String| {
            let Some(rest) = inside(one, path).map(|rest| &rest[1..]) else {
                return true;
            };
            let at = rest.split('.').next().unwrap_or_default();
            let now = sources.iter().position(|source| source.to_string() == at);
            if let Some(now) = now {
                *one = format!("{path}.{now}{}", &rest[at.len()..]);
            }
            now.is_some()
        };
        self.unsure.retain_mut(follows);
        self.open.retain_mut(follows);
        self.unread.retain_mut(|(one, _)| follows(one));
    }

    /// What is kept and printed: without points that were begun and stayed empty, and entries that say nothing.
    pub fn tidied(&self) -> Self {
        let mut tidy = self.clone();
        for Section { list, .. } in &SECTIONS {
            let entries = &json(&tidy.document)[list.as_str()];
            let mut full = tidy.places(list.as_str());
            full.retain(|&at| !texts(&entries[at]).is_empty());
            tidy.arrange(list.as_str(), &full);
        }
        for job in &mut tidy.document.work {
            job.highlights.retain(|point| !trimmed(point).is_empty());
        }
        let links = &mut tidy.document.basics.profiles;
        links.retain(|link| !trimmed(&link.url).is_empty());
        tidy
    }
}

/// The first job or school that no form can take yet, by the path of what it lacks, and what to do about it.
pub fn unfinished(document: &ResumeDocument) -> Option<(String, &'static str)> {
    let is_empty = |text: &String| trimmed(text).is_empty();
    let jobs = document.work.iter().enumerate().filter_map(|(at, job)| {
        let words = "Say what the job was and at which company, or take it out.";
        let lacks = [("position", &job.position), ("name", &job.name)];
        let (field, _) = lacks.into_iter().find(|(_, text)| is_empty(text))?;
        Some((format!("work.{at}.{field}"), words))
    });
    let schools = document.education.iter().enumerate().filter_map(|(at, school)| {
        let is_known = |text: &Option<String>| text.as_ref().is_some_and(|text| !is_empty(text));
        let (field, words) = if is_empty(&school.institution) {
            ("institution", "Say which school it was, or take it out.")
        } else if !is_known(&school.study_type) && !is_known(&school.area) {
            (
                "studyType",
                "Say what you earned there, such as High school diploma, or take the school out.",
            )
        } else {
            return None;
        };
        Some((format!("education.{at}.{field}"), words))
    });
    jobs.chain(schools).next()
}

/// What people and PDFs put before a point.
const MARKERS: &str = "•▪◦·*-–■□●○◆◇►▸▶➢➤✓✔❖✦";

/// A point as it is typed, or several as they come out of a paste: one a line, without their marks.
pub fn points_in(text: &str) -> Vec<String> {
    if !text.contains('\n') {
        return vec![text.to_owned()];
    }
    let points = text.split('\n').map(unmarked).filter(|line| !line.is_empty());
    let points: Vec<_> = points.map(str::to_owned).collect();
    if points.is_empty() { vec![String::new()] } else { points }
}

fn unmarked(line: &str) -> &str {
    let line = trimmed(line);
    match line.strip_prefix(|one| MARKERS.contains(one)) {
        // A mark stands apart from its line. "-5% cost" begins with a number.
        Some(rest) if trimmed(rest) != rest => trimmed(rest),
        _ => line,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Pasted {
    pub points: Vec<String>,
    /// The last point something was pasted into.
    pub last: usize,
    /// How many lines did not fit.
    pub left: usize,
}

/// Lines pasted into a point, in place of what was marked there: `marked` counts as browsers do, in UTF-16. Only as many
/// as a job still takes, so that no point that was there goes.
pub fn pasted_at(points: &[String], at: usize, marked: (usize, usize), text: &str) -> Pasted {
    let value = points.get(at).map(String::as_str).unwrap_or_default();
    let (before, after) = (&value[..byte_at(value, marked.0)], &value[byte_at(value, marked.1)..]);
    let mut lines = points_in(text);
    let all = lines.len();
    lines.truncate((MOST_POINTS + 1).saturating_sub(points.len()).max(1));
    let (kept, left) = (lines.len(), all - lines.len());
    lines[0].insert_str(0, before);
    lines[kept - 1].push_str(after);
    let mut points = points.to_vec();
    let place = at.min(points.len())..(at + 1).min(points.len());
    points.splice(place, lines.iter().map(|line| cut(line, MOST_IN_POINT).to_owned()));
    Pasted {
        points,
        last: at + kept - 1,
        left,
    }
}

fn byte_at(text: &str, units: usize) -> usize {
    let mut seen = 0;
    let found = text.char_indices().find(|(_, one)| {
        let is_there = seen >= units;
        seen += one.len_utf16();
        is_there
    });
    found.map_or(text.len(), |(at, _)| at)
}

fn cut(text: &str, most: usize) -> &str {
    text.char_indices().nth(most).map_or(text, |(end, _)| &text[..end])
}

/// "Go, PostgreSQL (since 9.6, on call), Kafka": a comma inside brackets belongs to the skill.
pub fn skills_in(text: &str) -> Vec<String> {
    // From the end, because only a bracket that closes later makes a comma one of the skill's own.
    let (mut skills, mut end, mut in_brackets) = (Vec::new(), text.len(), false);
    for (at, one) in text.char_indices().rev() {
        match one {
            '(' | ')' => in_brackets = one == ')',
            ',' | ';' | '\n' if !in_brackets => {
                skills.push(&text[at + 1..end]);
                end = at;
            }
            _ => {}
        }
    }
    skills.push(&text[..end]);
    let skills = skills.into_iter().rev().map(|skill| cut(trimmed(skill), 400));
    let skills = skills.filter(|skill| !skill.is_empty());
    skills.take(60).map(str::to_owned).collect()
}

const NETWORKS: [(&str, &str); 4] = [
    ("LinkedIn", "linkedin.com/"),
    ("GitHub", "github.com/"),
    ("GitLab", "gitlab.com/"),
    ("Xing", "xing.com/"),
];

/// A link with the name of its network, where its address says it.
pub fn link_of(url: &str) -> WebProfile {
    let address = url.to_ascii_lowercase();
    let known = NETWORKS.iter().find(|(_, host)| address.contains(host));
    WebProfile {
        network: known.map(|(network, _)| *network).unwrap_or_default().into(),
        url: url.into(),
    }
}

/// Where a path leads, in words: "Experience, Backend Engineer at Marlin Freight".
pub fn place_words(document: &ResumeDocument, path: &str) -> String {
    let mut parts = path.split('.');
    let (list, at) = (parts.next().unwrap_or_default(), parts.next());
    if list == "basics" {
        return match at {
            Some("summary") => "Summary",
            Some("label") => "Headline",
            _ => "Contact",
        }
        .into();
    }
    let Some(section) = SECTIONS.iter().find(|section| section.list.as_str() == list) else {
        return String::new();
    };
    let at = at.and_then(|at| at.parse().ok());
    let Some([name, _]) = at.and_then(|at| section.list.says(document, at)) else {
        return section.title.into();
    };
    let job = at
        .filter(|_| section.list == List::Work)
        .and_then(|at| document.work.get(at));
    let company = job.filter(|job| !job.position.is_empty() && !job.name.is_empty());
    let company = company.map(|job| format!(" at {}", job.name)).unwrap_or_default();
    joined(&[section.title, &(name + &company)], ", ")
}

/// Where the characters are that the fonts do not have.
pub fn places_of(document: &ResumeDocument, characters: &[String]) -> Vec<String> {
    let has_one = |text: &str| characters.iter().any(|character| text.contains(character));
    let found = texts(document).into_iter().filter(|(_, text)| has_one(text));
    found.map(|(path, _)| path).collect()
}

/// What kind of change this is, for its first words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Words,
    New,
    LeftOut,
    Order,
}

pub fn kind_of(change: &ResumeChange) -> Change {
    let mut parts = change.path.split('.');
    let is_list = |name| SECTIONS.iter().any(|section| section.list.as_str() == name);
    let is_whole_list = parts.next().is_some_and(is_list)
        && match (parts.next(), parts.next(), parts.next()) {
            (None, ..) => true,
            (Some(at), Some("highlights"), None) => at.parse::<usize>().is_ok(),
            _ => false,
        };
    match (&change.before, &change.after) {
        (_, None) => Change::LeftOut,
        (None, _) => Change::New,
        _ if is_whole_list => Change::Order,
        _ => Change::Words,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use resume::samples::{engineer, nurse};
    use serde_json::json;

    fn editing(unsure: &[&str], open: &[&str]) -> Editing {
        let paths = |paths: &[&str]| paths.iter().map(|&path| path.into()).collect();
        Editing {
            document: nurse(),
            unsure: paths(unsure),
            open: paths(open),
            unread: Vec::new(),
        }
    }

    #[test]
    fn a_date_nobody_can_read_follows_its_job_and_goes_with_it() {
        let mut now = editing(&[], &[]);
        let before = now.document.clone();
        now.write_unread("work.0.startDate", "Summer".into());
        now.write_unread("work.0.startDate", "Summer 2024".into());
        assert_eq!(now.document, before);
        now.shift("work", 0, Way::Down);
        assert_eq!(now.unread_at("work.0.startDate"), None);
        assert_eq!(now.unread_at("work.1.startDate"), Some("Summer 2024"));
        let mut less = now.clone();
        less.remove("work", 1);
        assert_eq!(less.unread, []);
        now.write("work.1.startDate", &"2024-06");
        assert_eq!(now.unread, []);
    }

    fn is_taken(document: &Value) -> bool {
        contract::read::<ResumeDocument>(document.clone()).is_ok()
    }

    #[test]
    fn a_job_needs_its_title_and_its_company_and_a_school_its_name_and_what_was_earned() {
        let lacks = |path: &str| {
            let document = with_value(&nurse(), path, &" ");
            unfinished(&document).map(|(path, _)| path)
        };
        assert_eq!(unfinished(&nurse()), None);
        assert_eq!(
            unfinished(&ResumeDocument::default()),
            None,
            "nobody has to have worked"
        );
        for path in ["work.0.position", "work.1.name", "education.0.institution"] {
            assert_eq!(lacks(path).as_deref(), Some(path));
        }
        assert_eq!(lacks("education.0.area"), None);
        // Without either no form takes the school.
        let mut document = nurse();
        document.education[0].study_type = None;
        assert_eq!(unfinished(&document), None);
        document.education[0].area = None;
        assert_eq!(
            unfinished(&document).map(|(path, _)| path).as_deref(),
            Some("education.0.studyType")
        );
    }

    #[test]
    fn the_form_reaches_every_value_a_resume_can_have() {
        let empty = json(&ResumeDocument::default());
        let lists: Vec<_> = empty
            .as_object()
            .unwrap()
            .keys()
            .filter(|name| *name != "basics")
            .collect();
        assert_eq!(lists.len(), SECTIONS.len());
        for section in &SECTIONS {
            let list = section.list.as_str();
            let blank = section.list.blank();
            for name in blank.as_object().unwrap().keys() {
                let has_line = section.lines.iter().any(|line| line.name == name);
                assert!(has_line || name == "highlights" || name == "keywords", "{list}.{name}");
            }
            for line in section.lines {
                assert!(
                    blank
                        .get(line.name)
                        .is_some_and(|value| value.is_null() != line.required),
                    "{line:?}"
                );
                for (length, fits) in [(line.max, true), (line.max + 1, false)] {
                    let mut document = empty.clone();
                    document[list] = json!([blank]);
                    document[list][0][line.name] = "a".repeat(length).into();
                    let is_month = matches!(line.kind, Kind::Month | Kind::MonthOrPresent);
                    assert_eq!(is_taken(&document), fits && !is_month, "{line:?}");
                }
            }
            for (count, fits) in [(section.max, true), (section.max + 1, false)] {
                let mut document = empty.clone();
                document[list] = vec![blank.clone(); count].into();
                assert_eq!(is_taken(&document), fits, "{list}");
            }
        }
    }

    #[test]
    fn what_a_person_writes_is_no_longer_a_guess() {
        let mut now = editing(&["work.0.position", "work.0.name", "work.0.positions"], &[]);
        now.write("work.0.position", &"Charge Nurse");
        assert_eq!(
            text_at(&now.document, "work.0.position").as_deref(),
            Some("Charge Nurse")
        );
        assert_eq!(now.unsure, ["work.0.name", "work.0.positions"]);
        now.check("work.0");
        assert_eq!(now.unsure, [""; 0]);
    }

    #[test]
    fn what_a_place_does_not_take_changes_nothing() {
        for (path, value) in [
            ("work.9.position", json!("Nurse")),
            ("work.0.position", json!(null)),
            ("work", json!("Nurse")),
        ] {
            assert_eq!(with_value(&nurse(), path, &value), nurse(), "{path}");
        }
        assert_eq!(
            with_value(&nurse(), "work.0.location", &None::<String>).work[0].location,
            None
        );
    }

    #[test]
    fn marks_and_open_entries_go_where_their_entry_goes_and_leave_with_it() {
        let before = editing(
            &["basics.name", "work.0.name", "work.1.position"],
            &["work.1", "skills.0"],
        );
        let mut down = before.clone();
        down.shift("work", 0, Way::Down);
        let names = down.document.work.iter().map(|job| job.name.as_str());
        assert!(names.eq(["Hillcrest Example Clinic", "Lakeside Example Hospital"]));
        assert_eq!(down.unsure, ["basics.name", "work.1.name", "work.0.position"]);
        assert_eq!(down.open, ["work.0", "skills.0"]);
        down.shift("work", 1, Way::Up);
        assert_eq!(down, before);
        for (at, way) in [(0, Way::Up), (1, Way::Down), (2, Way::Up), (9, Way::Up)] {
            down.shift("work", at, way);
            assert_eq!(down, before);
        }
        let mut less = before;
        less.remove("work", 0);
        assert_eq!(less.document.work, nurse().work[1..]);
        assert_eq!(less.unsure, ["basics.name", "work.0.position"]);
        assert_eq!(less.open, ["work.0", "skills.0"]);
    }

    #[test]
    fn ten_entries_and_more_keep_their_own_marks() {
        let mut now = editing(&["work.1.name", "work.11.name"], &[]);
        now.document.work = vec![nurse().work[0].clone(); 12];
        now.remove("work", 1);
        assert_eq!(now.unsure, ["work.10.name"]);
    }

    #[test]
    fn what_is_begun_and_empty_is_neither_saved_nor_printed_and_marks_still_point_to_their_entry() {
        let mut now = editing(&[], &[]);
        now.add(List::Work);
        assert_eq!(now.open, ["work.2"]);
        assert_eq!(now.document.work[2].highlights, [""], "a point to write in");
        now.shift("work", 2, Way::Up);
        now.shift("work", 1, Way::Up);
        assert_eq!(now.open, ["work.0"]);
        now.unsure = vec!["work.1.name".into()];
        let points = &mut now.document.work[1].highlights;
        points.insert(0, String::new());
        points.push("  ".into());
        now.add_link();
        assert_eq!(now.open, ["work.0", "basics.profiles.1"]);
        let tidy = now.tidied();
        assert_eq!(tidy.document, nurse());
        assert_eq!(tidy.unsure, ["work.0.name"]);
    }

    #[test]
    fn a_paste_becomes_points_and_typing_is_left_as_it_is_typed() {
        assert_eq!(points_in("Ran the ward "), ["Ran the ward "]);
        assert_eq!(
            points_in("• Ran the ward\n\n- Trained two nurses\n  3 nights a week\n-5% cost\n◦"),
            ["Ran the ward", "Trained two nurses", "3 nights a week", "-5% cost", "◦"]
        );
        assert_eq!(points_in("\n"), [""]);
    }

    #[test]
    fn pasted_lines_go_where_the_cursor_is_and_never_push_out_a_point_that_was_there() {
        let strings = |points: &[&str]| -> Vec<String> { points.iter().map(|&point| point.into()).collect() };
        let long = "Ran the ward ".repeat(60);
        let long = long.trim();
        let pasted = pasted_at(
            &strings(&["Led nights", "Trained nurses"]),
            0,
            (4, 10),
            &format!("• {long}\n• {long}"),
        );
        assert_eq!(pasted.points, [&format!("Led {long}"), long, "Trained nurses"]);
        assert_eq!((pasted.last, pasted.left), (1, 0));

        let mut full: Vec<_> = (0..MOST_POINTS - 1).map(|at| format!("Point {at}")).collect();
        let pasted = pasted_at(&full, 0, (5, 5), "a\nb\nc\nd");
        assert_eq!(pasted.points[..2], ["Pointa", "b 0"]);
        assert_eq!(pasted.points[2..], full[1..]);
        assert_eq!((pasted.points.len(), pasted.last, pasted.left), (MOST_POINTS, 1, 2));
        full.push("Last".into());
        let pasted = pasted_at(&full, 0, (7, 7), "x\ny");
        assert_eq!((pasted.points.last().unwrap().as_str(), pasted.left), ("Last", 1));

        // A browser counts this hawk as two, and nothing is cut inside it.
        assert_eq!(
            pasted_at(&strings(&["\u{1f985} Led"]), 0, (2, 3), ": ").points,
            ["\u{1f985}: Led"]
        );
        let points = pasted_at(&strings(&["\u{1f985}"]), 0, (0, 0), &"a".repeat(MOST_IN_POINT)).points;
        assert_eq!(points, ["a".repeat(MOST_IN_POINT)]);
    }

    #[test]
    fn skills_are_split_at_commas_except_inside_brackets() {
        assert_eq!(
            skills_in("Go, C, R (tidy, base),, SQL\nPython; "),
            ["Go", "C", "R (tidy, base)", "SQL", "Python"]
        );
        assert_eq!(skills_in("Go (since, 2019"), ["Go (since", "2019"]);
        assert_eq!(skills_in(""), [""; 0]);
        // A sentence in place of a list is cut to what the contract takes, or nothing at all could be saved.
        let mut said = json(&engineer());
        said["skills"] = json!([{ "name": "", "keywords": skills_in(&"word ".repeat(200)) }]);
        assert!(is_taken(&said));
        said["skills"][0]["keywords"] = skills_in(&"word, ".repeat(200)).into();
        assert!(is_taken(&said));
        for group in engineer().skills {
            assert_eq!(skills_in(&group.keywords.join(", ")), group.keywords);
        }
    }

    #[test]
    fn a_link_knows_its_network_by_its_address() {
        assert_eq!(link_of("linkedin.com/in/example-dana").network, "LinkedIn");
        assert_eq!(link_of("https://GitHub.com/example-dana").network, "GitHub");
        assert_eq!(link_of("https://example.com").network, "");
    }

    #[test]
    fn a_folded_school_is_called_by_its_degree_or_by_its_name() {
        let mut document = ResumeDocument::default();
        let mut says = |study_type: Option<&str>, area: Option<&str>| {
            document.education = vec![School {
                institution: "Example College".into(),
                study_type: study_type.map(Into::into),
                area: area.map(Into::into),
                end_date: Some("2020".into()),
                ..School::default()
            }];
            List::Education.says(&document, 0).unwrap()
        };
        assert_eq!(
            says(Some("BSc"), Some("Nursing")),
            ["BSc Nursing", "Example College, 2020"]
        );
        assert_eq!(says(None, Some("Nursing")), ["Nursing", "Example College, 2020"]);
        assert_eq!(says(None, None), ["Example College", "2020"]);
    }

    #[test]
    fn every_place_of_a_resume_has_a_name_a_person_knows() {
        for (path, _) in texts(&engineer()) {
            assert_ne!(place_words(&engineer(), &path), "", "{path}");
        }
        for (path, words) in [
            (
                "work.1.highlights.0",
                "Experience, Staff Nurse at Hillcrest Example Clinic",
            ),
            ("basics.location.city", "Contact"),
            ("basics.summary", "Summary"),
            ("basics.label", "Headline"),
            ("skills", "Skills"),
            ("work.9.name", "Experience"),
            ("hobbies.0", ""),
        ] {
            assert_eq!(place_words(&nurse(), path), words);
        }
        let mut begun = nurse();
        begun.work[0].position.clear();
        assert_eq!(place_words(&begun, "work.0"), "Experience");
        begun.work[1].name.clear();
        assert_eq!(place_words(&begun, "work.1"), "Experience, Staff Nurse");
        for list in SECTIONS.iter().map(|section| section.list) {
            for at in 0..list.len(&engineer()) {
                let words = list.says(&engineer(), at).unwrap();
                assert!(words.iter().all(|line| !line.is_empty()), "{words:?}");
            }
            assert_eq!(list.says(&engineer(), list.len(&engineer())), None);
        }
        assert_eq!(places_of(&nurse(), &["é".into()]), [""; 0]);
        let found = places_of(&nurse(), &["$".into(), "%".into(), "3".into()]);
        assert!(found.contains(&"work.0.highlights.0".into()));
    }

    #[test]
    fn a_change_says_what_kind_it_is() {
        let kind = |path: &str, before: Option<&str>, after: Option<&str>| {
            kind_of(&ResumeChange {
                path: path.into(),
                before: before.map(Into::into),
                after: after.map(Into::into),
            })
        };
        assert_eq!(kind("work.0.highlights.1", Some("a"), None), Change::LeftOut);
        assert_eq!(kind("skills", None, Some("b")), Change::New);
        for path in ["work", "skills", "work.12.highlights"] {
            assert_eq!(kind(path, Some("a"), Some("b")), Change::Order, "{path}");
        }
        for path in [
            "basics",
            "work.0",
            "work.0.highlights.1",
            "work.x.highlights",
            "basics.0.highlights",
        ] {
            assert_eq!(kind(path, Some("a"), Some("b")), Change::Words, "{path}");
        }
    }
}
