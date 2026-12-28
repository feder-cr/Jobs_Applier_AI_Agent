//! What the titles and the years on a resume add up to, and how the work and the level of a job compare with that.

use crate::Opening;
use crate::level::{self, Step};
use crate::own::Own;
use crate::title::{Sure, Title, nearest};
use crate::work::{Kind, LEXICON, closeness};
use contract::Field;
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
    /// The same, of the titles that say more than the name of a kind of work, with how a job of these very words compares.
    in_these_words: Vec<(Vec<String>, Close)>,
    fields: Vec<Field>,
    /// Whether the lists know any of the titles.
    is_known: bool,
    /// What they work as now. Two for "Accountant / Office Manager".
    now: Vec<Now>,
    years: Option<i64>,
}

/// The work of the newest title.
#[derive(Debug, Clone)]
struct Now {
    title: Title,
    /// How far they are in it: as the title says, or their years.
    step: Option<Step>,
    leads: bool,
}

/// How a job compares with the title on a resume that comes closest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Close {
    pub work: Work,
    /// From 0 to 1.
    closeness: f32,
    /// How much the title counts, from 0 to 1: the newest most.
    recent: f32,
    /// How sure it is that the title on the resume means this work.
    sure: Sure,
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
    pub fn new(titles: &[Own], years: Option<i64>) -> Self {
        let past = past(titles);
        let unknown = titles.iter().filter(|own| own.title.sure == Sure::Unknown);
        let kinds = titles.iter().flat_map(|own| &own.title.kinds);
        let now = newest(titles).map(|own| Now {
            title: own.title.clone(),
            step: step(&own.title, titles, years),
            leads: own.title.leads(),
        });
        Self {
            closest: LEXICON.all().map(|kind| closest(kind, &past)).collect(),
            unknown_titles: unknown.map(|own| own.title.telling.iter().cloned().collect()).collect(),
            said: titles
                .iter()
                .map(|own| own.title.all.clone())
                .filter(|all| !all.is_empty())
                .collect(),
            in_these_words: past.iter().filter_map(in_these_words).collect(),
            fields: kinds.filter_map(|kind| LEXICON.field(*kind)).collect(),
            is_known: titles.iter().any(|own| !own.title.kinds.is_empty()),
            now: now.collect(),
            years,
        }
    }

    /// What they do now, as a job sees it: of an accountant who runs the office as well, a job for an office manager sees that.
    /// A "shift supervisor" beside a barista leads the baristas.
    fn now_for(&self, job: &Title) -> Option<&Now> {
        let closest = self.now.iter().map(|now| now.title.closeness(job)).fold(0.0, f32::max);
        let is_it = |now: &&Now| now.title.closeness(job) >= closest || now.title.kinds.is_empty();
        let mut same = self.now.iter().filter(is_it);
        same.clone()
            .find(|now| now.leads == job.leads())
            .or_else(|| same.next())
    }

    /// How the work of a job compares, by its title, and by its field where the title says nothing.
    pub fn work(&self, title: &Title, field: Option<Field>) -> Close {
        let by_kind = title.kinds.iter().map(|kind| self.closest[kind.place()]);
        let by_kind = by_kind.max_by(|one, other| one.total().total_cmp(&other.total()));
        if let Some(close) = by_kind.filter(|_| self.is_known) {
            let said = self.in_these_words.iter().filter(|(words, _)| *words == title.all);
            let said = said.map(|(_, said)| *said).filter(|said| said.total() >= close.total());
            return said
                .max_by(|one, other| one.total().total_cmp(&other.total()))
                .unwrap_or(close);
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
            sure: Sure::Named,
        }
    }

    /// How sure it is that the work of a job is the one it was compared as. The same words mean the same work, whether or not
    /// a list knows what that is.
    pub fn sure(&self, title: &Title, close: Close) -> Sure {
        let is_said = self.said.contains(&title.all);
        match (title.sure, close.sure) {
            // Two "planners" can still be of a city and of a factory.
            (Sure::Torn, _) if is_said && title.telling.is_empty() => Sure::Guessed,
            (_, Sure::Named | Sure::Guessed) if is_said => Sure::Named,
            (Sure::Named, Sure::Guessed | Sure::Torn) => Sure::Guessed,
            (sure, _) => sure,
        }
    }

    /// How the level of a job compares, by what its title says, or the years it asks for, or the level it is filed under.
    pub fn level(&self, title: &Title, job: &Opening, work: Work) -> Fit {
        let Some(now) = self.now_for(title) else {
            return Fit::Unknown;
        };
        let Some(own) = now.step else {
            return Fit::Unknown;
        };
        let filed = job.level.and_then(level::step_of);
        if [Work::Left, Work::CloseToLeft].contains(&work) {
            // How far they were is not known, but who did the work is no intern in it.
            let is_to_learn = title.step == Some(Step::Learning);
            return if is_to_learn { Fit::Below(2) } else { Fit::Unknown };
        }
        if title.any_years() {
            return level_where_years_do_not_count(title, own, now.leads);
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
}

/// A nurse of one year and one of twenty do the same work. Who still learns does not, and who leads others does not.
/// Its title says so. Where a job is filed says little here: many a shop files all that it offers as internships.
fn level_where_years_do_not_count(title: &Title, own: Step, they_lead: bool) -> Fit {
    let up = |step: Step| Fit::of(step.up_from(own));
    match (title.leads(), title.step) {
        // Who starts is further from a team of their own than others.
        (true, step) if !they_lead && own <= Step::Starting => up(step.unwrap_or(Step::Leading)),
        (true, _) if !they_lead => Fit::ToLead,
        (false, _) if they_lead => Fit::NotToLead,
        (_, Some(step)) if step <= Step::Starting && own > step => up(step),
        (_, step) if own == Step::Learning && step != Some(own) => Fit::Above(1),
        // A "lead electrician" and a "director of nursing" are a step up, and for one who leads others only the last.
        (leads, Some(step)) if own < Step::Leading && step >= [Step::Leading, Step::Directing][usize::from(leads)] => {
            Fit::Above(1)
        }
        _ => Fit::Right,
    }
}

/// The newest title, or both halves of it.
fn newest(titles: &[Own]) -> impl Iterator<Item = &Own> {
    titles.iter().filter(|own| own.age == 0)
}

/// How far someone is in the work of their newest title.
fn step(newest: &Title, titles: &[Own], years: Option<i64>) -> Option<Step> {
    const YEARS_OF_A_JUNIOR: i64 = 3;
    let mut older = titles.iter().filter(|own| own.age > 0);
    match (newest.step, years) {
        // Years make a junior more than that, unless they were spent in other work.
        (Some(Step::Starting), Some(years))
            if years > YEARS_OF_A_JUNIOR && older.any(|own| is_in_line(&own.title, newest)) =>
        {
            Some(Step::Settled)
        }
        (Some(step), _) => Some(step),
        (None, Some(years)) => Some(Step::after(years)),
        (None, None) => newest.any_years().then_some(Step::Settled),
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
    is_newest: bool,
    recent: f32,
}

fn past(titles: &[Own]) -> Vec<Past<'_>> {
    let each = titles.iter().map(|Own { title, age, .. }| {
        let when = match () {
            () if *age == 0 || newest(titles).any(|now| title.closeness(&now.title) >= closeness::PART) => When::Now,
            () if newest(titles).any(|now| is_in_line(title, &now.title)) => When::Before,
            () => When::Elsewhere,
        };
        let age = *age as f32;
        let recent = match when {
            When::Now => 1.0 - 0.03 * age,
            When::Before => 0.9 - 0.04 * age,
            When::Elsewhere => 0.8 - 0.05 * age,
        };
        Past {
            title,
            when,
            is_newest: age == 0.0,
            recent: recent.max(0.4),
        }
    });
    each.collect()
}

/// How a job compares that has the very words of a title, when they say more than the name of a kind of work. Whatever a
/// "conformity engineer" is, two of them do the same. Two "engineers" need not.
fn in_these_words(past: &Past) -> Option<(Vec<String>, Close)> {
    let work = match past.when {
        When::Now => Work::Same,
        When::Before => Work::Earlier,
        When::Elsewhere => Work::Left,
    };
    let close = Close {
        work,
        closeness: closeness::SAME,
        recent: past.recent,
        sure: Sure::Named,
    };
    (!past.title.telling.is_empty()).then(|| (past.title.all.clone(), close))
}

/// How a kind of work compares with the title that comes closest to it.
fn closest(kind: Kind, past: &[Past]) -> Close {
    // Who went from "software engineer" to "backend engineer" is no nearer to the frontend for having been the first.
    let is_narrower_now = |own: &Kind| {
        let mut newest = past
            .iter()
            .filter(|past| past.is_newest)
            .flat_map(|past| &past.title.kinds);
        LEXICON.is_part_of(kind, *own) && newest.any(|new| LEXICON.is_part_of(*new, *own))
    };
    let compare = |Past {
                       title, when, recent, ..
                   }: &Past| {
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
            sure: if title.kinds.len() > 1 { title.sure } else { Sure::Named },
        }
    };
    let far = Close {
        work: Work::Other,
        closeness: closeness::NONE,
        recent: 1.0,
        sure: Sure::Named,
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
