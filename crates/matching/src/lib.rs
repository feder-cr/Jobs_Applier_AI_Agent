//! Which jobs fit a resume, by plain rules: titles, level, skills and place. No AI has a part in it, so it costs nothing,
//! answers in no time, says the same each time it is asked, and says why. The README has the rules and their weights.

mod career;
mod facts;
mod leave;
mod level;
mod own;
mod place;
mod score;
mod skills;
mod studies;
mod title;
mod words;
mod work;

pub use facts::{facts_from, titles_to_look_for};
pub use words::as_most_ads_say;

use career::Career;
use contract::{Field, JobMatch, Level, ResumeFacts, Workplace};
use own::own_titles;
use place::Home;
use score::{Compared, Words};
use skills::{Asked, Shown};
use std::collections::HashSet;
use title::{Sure, Title};

/// Whether a line has the name of a kind of work in it, in any of the seven languages: "Dental Hygienist", and not "Bright Smile
/// Dental". True only when it is sure, which it is not of "account executive": that one can sell, or do accounts.
pub fn names_work(line: &str) -> bool {
    Title::read(line).sure == Sure::Named
}

/// What is known of a job. What nobody knows is left empty, and counts neither for it nor against it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Opening<'a> {
    pub title: &'a str,
    pub level: Option<Level>,
    pub field: Option<Field>,
    pub workplace: Option<Workplace>,
    /// "Austin, TX, United States"
    pub places: &'a [String],
    /// Two letters each.
    pub countries: &'a [String],
    /// The skills it names, as it names them.
    pub skills: &'a [String],
    /// What it asks for, in whole sentences. Its years of work are read from here, and its skills when `skills` is empty.
    pub asks: &'a str,
}

/// A resume, made ready once to be compared with many jobs.
#[derive(Debug, Clone)]
pub struct Matcher {
    career: Career,
    shown: Shown,
    home: Home,
}

impl Matcher {
    pub fn new(facts: &ResumeFacts) -> Self {
        let shown = Shown::new(facts);
        let titles = own_titles(facts, &shown);
        Self {
            career: Career::new(&titles, facts.years),
            shown: shown.with_what_goes_with(&titles),
            home: Home::new(facts.place.as_deref(), facts.country.as_deref()),
        }
    }

    /// How well a job fits, why, and which of its skills the resume shows.
    pub fn compare(&self, job: &Opening) -> JobMatch {
        self.compared(job).judged()
    }

    /// How well a job fits, from 0 to 100: finer than the five values, to put many jobs in an order.
    pub fn points(&self, job: &Opening) -> u8 {
        self.compared(job).points() as u8
    }

    fn compared(&self, job: &Opening) -> Compared {
        let title = Title::read(job.title).meant_in(job.field);
        let close = self.career.work(&title, job.field);
        let skills = self.skills(&title, job);
        Compared {
            level: self.career.level(&title, job, close.work),
            title: self.words(&title, job.title),
            is_of_their_subject: !title.is_of_any_subject() || self.has_the_subject(&title, &skills),
            skills,
            distance: self.home.distance(job.workplace, job.places, job.countries),
            sure: self.career.sure(&title, close),
            close,
        }
    }

    fn skills(&self, title: &Title, job: &Opening) -> Vec<Asked> {
        let mut asked: Vec<Asked> = job.skills.iter().filter_map(|skill| self.shown.answer(skill)).collect();
        if asked.is_empty() {
            asked = self.shown.answers_to(job.asks, title);
        }
        let in_title = skills::tools_in_title(job.title, title.is_technical());
        asked.extend(self.shown.lacking(in_title, &asked));
        let mut seen = HashSet::new();
        asked.retain(|asked| seen.insert(words::plain(&asked.name)));
        asked
    }

    /// Whether anything says that a job for a "researcher" is in a subject of theirs: most words of its title, a skill that a
    /// list knows, or two that none does.
    fn has_the_subject(&self, title: &Title, skills: &[Asked]) -> bool {
        const ENOUGH: f32 = 0.8;
        let known = title.telling.iter().filter(|word| self.shown.has_word(word)).count();
        let told: f32 = skills.iter().map(Asked::tells_of_the_subject).sum();
        known > 0 && known * 2 >= title.telling.len() || told >= ENOUGH
    }

    fn words(&self, title: &Title, written: &str) -> Words {
        let mut tools = skills::tools_in_title(written, title.is_technical());
        tools.retain(|tool| !self.shown.is_written_in(*tool));
        if !tools.is_empty() {
            return match tools.into_iter().any(|tool| self.shown.has(tool)) {
                true => Words::KnownTool,
                false => Words::NewTool,
            };
        }
        if title.telling.is_empty() {
            return Words::None;
        }
        let is_known = title.telling.iter().any(|word| self.shown.has_word(word));
        if is_known { Words::Known } else { Words::New }
    }
}
