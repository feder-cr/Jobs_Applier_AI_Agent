//! What the titles and the years on a resume add up to, and how the work and the level of a job compare with that.

use crate::Opening;
use crate::level::{self, Step};
use crate::title::{Sure, Title, nearest};
use crate::work::{Kind, LEXICON, closeness};
use contract::{Field, ResumeFacts};
use std::collections::HashSet;

/// The work on a resume, made ready to be compared with.
#[derive(Debug, Clone)]
pub struct Career {
    /// How close each kind of work there is comes to the work on the resume, by [`Kind::place`].
    closest: Vec<Close>,
    /// The words that tell what the work is, of the titles that no list knows.
    unknown_titles: Vec<HashSet<String>>,
    /// The words of each title, as in [`Title::all`].
    said: HashSet<Vec<String>>,
    fields: Vec<Field>,
    /// Whether the lists know any of the titles.
    is_known: bool,
    /// How far they are: as their newest title says, or their years.
    step: Option<Step>,
    /// Their newest work is to lead others.
    leads: bool,
    years: Option<i64>,
}

/// How a job compares with the title on a resume that comes closest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Close {
    pub work: Work,
    /// From 0 to 1.
    closeness: f32,
    /// How much the title counts, from 0 to 1: the newest most.
    recent: f32,
    /// The title on the resume has several meanings, and this is one of them.
    is_guess: bool,
}

impl Close {
    pub fn total(self) -> f32 {
        self.closeness * self.recent
    }

    /// One of the two is a part of the other.
    pub fn is_part(self) -> bool {
        self.closeness == closeness::PART
    }
}

/// How the work of a job compares with the work on a resume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    Same,
    /// It was the same before the work they do now.
    Earlier,
    /// It was the same, in a line of work they left. How far they were there does not say how far they are.
    Left,
    Close,
    /// It is close to work in a line that they left.
    CloseToLeft,
    /// The same line of work, but not the same work.
    Line,
    Other,
    /// The title of the job, or of all the work on the resume, says nothing that can be compared.
    Unknown,
}

/// How the level of a job compares with the one of a resume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Right,
    /// It wants someone so many steps further.
    Above(i32),
    Below(i32),
    /// It is to lead others, which they do not do now.
    ToLead,
    /// They lead others now, and here they would not.
    NotToLead,
    Unknown,
}

impl Fit {
    fn of(up: i32) -> Self {
        match up {
            0 => Self::Right,
            1.. => Self::Above(up),
            _ => Self::Below(-up),
        }
    }
}

impl Career {
    pub fn new(facts: &ResumeFacts) -> Self {
        let read: Vec<Title> = facts.titles.iter().map(|title| Title::read(title)).collect();
        let mut titles = read.clone();
        titles.iter_mut().for_each(|title| title.meant_beside(&read));
        let past = past(&titles);
        let unknown = titles.iter().filter(|title| title.sure == Sure::Unknown);
        let kinds = titles.iter().flat_map(|title| &title.kinds);
        Self {
            closest: LEXICON.all().map(|kind| closest(kind, &past)).collect(),
            unknown_titles: unknown.map(|title| title.telling.iter().cloned().collect()).collect(),
            said: titles
                .iter()
                .map(|title| title.all.clone())
                .filter(|all| !all.is_empty())
                .collect(),
            fields: kinds.filter_map(|kind| LEXICON.field(*kind)).collect(),
            is_known: titles.iter().any(|title| !title.kinds.is_empty()),
            step: step(&titles, facts.years),
            leads: titles.first().is_some_and(Title::leads),
            years: facts.years,
        }
    }

    /// How the work of a job compares, by its title, and by its field where the title says nothing.
    pub fn work(&self, title: &Title, field: Option<Field>) -> Close {
        let by_kind = title.kinds.iter().map(|kind| self.closest[kind.place()]);
        let by_kind = by_kind.max_by(|one, other| one.total().total_cmp(&other.total()));
        if let Some(close) = by_kind.filter(|_| self.is_known) {
            return close;
        }
        let shared = self
            .unknown_titles
            .iter()
            .map(|words| share(words, &title.telling))
            .fold(0.0, f32::max);
        let is_same_field = field.is_some_and(|field| self.fields.contains(&field));
        // Nothing is known against it when the resume names no work that can be compared.
        let by_field = if is_same_field || !self.is_known {
            closeness::SAME_GROUP
        } else {
            closeness::SAME_FIELD
        };
        Close {
            // A "falconer" is a falconer, whether or not a list knows what that is.
            work: match shared {
                closeness::PART.. => Work::Same,
                closeness::SIBLINGS.. => Work::Close,
                _ => Work::Unknown,
            },
            closeness: by_field.max(shared),
            recent: 1.0,
            is_guess: false,
        }
    }

    /// How sure it is that the work of a job is the one it was compared as. The same words mean the same work, whether or not
    /// a list knows what that is.
    pub fn sure(&self, title: &Title, close: Close) -> Sure {
        match title.sure {
            _ if self.said.contains(&title.all) => Sure::Named,
            Sure::Named if close.is_guess => Sure::Guessed,
            sure => sure,
        }
    }

    /// How the level of a job compares, by what its title says, or the years it asks for, or the level it is filed under.
    pub fn level(&self, title: &Title, job: &Opening, work: Work) -> Fit {
        let Some(own) = self.step else {
            return Fit::Unknown;
        };
        let filed = job.level.and_then(level::step_of);
        if [Work::Left, Work::CloseToLeft].contains(&work) {
            // How far they were is not known, but who did the work is no intern in it.
            let is_to_learn = title.step == Some(Step::Learning);
            return if is_to_learn { Fit::Below(2) } else { Fit::Unknown };
        }
        if title.any_years() {
            return self.level_where_years_do_not_count(title, own);
        }
        let asked = level::years_asked(job.asks);
        let missing = match (asked, self.years) {
            (Some(asked), Some(years)) => ((asked.least - years + 1) / 2) as i32,
            _ => 0,
        };
        let by_title = title.step.map(|step| step.up_from(own));
        let by_years = asked.map(|asked| asked.step(self.years).up_from(own));
        // The level a job is filed under is a guess, so it moves by one step at most. An internship is no guess.
        let by_filed = filed.map(|step| match step {
            Step::Learning => step.up_from(own),
            _ => step.up_from(own).clamp(-1, 1),
        });
        match by_title.or(by_years).or(by_filed) {
            // Who starts takes an internship as well.
            Some(-1) if own == Step::Starting && self.years.is_none_or(|years| years <= 1) => Fit::Right,
            up if missing > 0 => Fit::Above(up.unwrap_or(0).max(missing)),
            Some(up) => Fit::of(up),
            None => Fit::Unknown,
        }
    }

    /// A nurse of one year and one of twenty do the same work. Who still learns does not, and who leads others does not.
    /// Its title says so. Where a job is filed says little here: many a shop files all that it offers as internships.
    fn level_where_years_do_not_count(&self, title: &Title, own: Step) -> Fit {
        let up = |step: Step| Fit::of(step.up_from(own));
        match (title.leads(), title.step) {
            // Who starts is further from a team of their own than others.
            (true, step) if !self.leads && own <= Step::Starting => up(step.unwrap_or(Step::Leading)),
            (true, _) if !self.leads => Fit::ToLead,
            (false, _) if self.leads => Fit::NotToLead,
            (_, Some(step)) if step <= Step::Starting && own > step => up(step),
            (_, step) if own == Step::Learning && step != Some(own) => Fit::Above(1),
            // A "lead electrician" and a "director of nursing" are a step up, and for one who leads others only the last.
            (leads, Some(step))
                if own < Step::Leading && step >= [Step::Leading, Step::Directing][usize::from(leads)] =>
            {
                Fit::Above(1)
            }
            _ => Fit::Right,
        }
    }
}

/// How far someone is.
fn step(titles: &[Title], years: Option<i64>) -> Option<Step> {
    const YEARS_OF_A_JUNIOR: i64 = 3;
    let newest = titles.first();
    let has_done_it_before = || titles.iter().skip(1).any(|title| is_in_line(title, &titles[0]));
    match (newest.and_then(|title| title.step), years) {
        // Years make a junior more than that, unless they were spent in other work.
        (Some(Step::Starting), Some(years)) if years > YEARS_OF_A_JUNIOR && has_done_it_before() => Some(Step::Settled),
        (Some(step), _) => Some(step),
        (None, Some(years)) => Some(Step::after(years)),
        (None, None) => newest.filter(|title| title.any_years()).map(|_| Step::Settled),
    }
}

/// When someone did the work of a title, seen from the work they do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// It is the newest title, or one for the same work.
    Now,
    /// It is in the same line of work.
    Before,
    /// It is in a line of work they left.
    Elsewhere,
}

/// A title of a resume beside its newest.
struct Past<'a> {
    title: &'a Title,
    when: When,
    recent: f32,
}

fn past(titles: &[Title]) -> Vec<Past<'_>> {
    let each = titles.iter().enumerate().map(|(age, title)| {
        let when = match () {
            () if age == 0 || title.closeness(&titles[0]) >= closeness::PART => When::Now,
            () if is_in_line(title, &titles[0]) => When::Before,
            () => When::Elsewhere,
        };
        let age = age as f32;
        let recent = match when {
            When::Now => 1.0 - 0.03 * age,
            When::Before => 0.9 - 0.04 * age,
            When::Elsewhere => 0.8 - 0.05 * age,
        };
        Past {
            title,
            when,
            recent: recent.max(0.4),
        }
    });
    each.collect()
}

/// How a kind of work compares with the title that comes closest to it.
fn closest(kind: Kind, past: &[Past]) -> Close {
    // Who went from "software engineer" to "backend engineer" is no nearer to the frontend for having been the first.
    let is_narrower_now = |own: &Kind| {
        let newest = &past[0].title.kinds;
        LEXICON.is_part_of(kind, *own) && newest.iter().any(|new| LEXICON.is_part_of(*new, *own))
    };
    let compare = |Past { title, when, recent }: &Past| {
        let own: Vec<Kind> = title
            .kinds
            .iter()
            .copied()
            .filter(|own| !is_narrower_now(own))
            .collect();
        let also: Vec<Kind> = own.iter().flat_map(|own| LEXICON.also(*own)).collect();
        // Whoever can do other work as well is as near to what is near to that, as long as it is in their own line.
        let closeness = match nearest(kind, &own) {
            own @ closeness::SAME_GROUP.. => own.max(nearest(kind, &also).min(closeness::PART)),
            other => other,
        };
        Close {
            work: match (closeness, when) {
                (closeness::PART.., When::Elsewhere) => Work::Left,
                (closeness::SIBLINGS.., When::Elsewhere) => Work::CloseToLeft,
                (closeness::PART.., When::Now) => Work::Same,
                (closeness::PART.., _) => Work::Earlier,
                (closeness::SIBLINGS.., _) => Work::Close,
                (closeness::SAME_GROUP.., _) => Work::Line,
                _ => Work::Other,
            },
            closeness,
            recent: *recent,
            is_guess: title.sure != Sure::Named && title.kinds.len() > 1,
        }
    };
    let far = Close {
        work: Work::Other,
        closeness: closeness::NONE,
        recent: 1.0,
        is_guess: false,
    };
    let best = past
        .iter()
        .map(compare)
        .max_by(|one, other| one.total().total_cmp(&other.total()));
    best.unwrap_or(far)
}

/// Whether the work of a title has to do with the newest work.
fn is_in_line(title: &Title, newest: &Title) -> bool {
    newest.kinds.is_empty() || title.closeness(newest) >= closeness::SAME_GROUP
}

/// How many of the words are shared, from 0 to 1.
fn share(words: &HashSet<String>, others: &[String]) -> f32 {
    if words.is_empty() || others.is_empty() {
        return 0.0;
    }
    let shared = others.iter().filter(|word| words.contains(*word)).count();
    2.0 * shared as f32 / (words.len() + others.len()) as f32
}
