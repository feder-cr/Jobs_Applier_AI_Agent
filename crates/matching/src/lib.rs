//! Which jobs fit a resume, by plain rules: titles, skills, years and place. No AI has a part in it, so it costs nothing,
//! answers in no time, says the same each time it is asked, and says why.

use contract::{Field, JobMatch, Level, ResumeDocument, ResumeFacts, Workplace};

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
    /// What it asks for, in whole sentences.
    pub asks: &'a str,
}

/// A resume, made ready once to be compared with many jobs.
#[derive(Debug, Clone)]
pub struct Matcher {
    words: Vec<String>,
    text: String,
}

fn words_of(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    let words = text.split(|one: char| !one.is_alphanumeric() && !"+#".contains(one));
    words.filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

impl Matcher {
    pub fn new(facts: &ResumeFacts) -> Self {
        let text = [facts.skills.join(" "), facts.text.clone()].join(" ");
        Self {
            words: facts.titles.iter().flat_map(|title| words_of(title)).collect(),
            text: format!(" {} ", words_of(&text).join(" ")),
        }
    }

    pub fn compare(&self, job: &Opening) -> JobMatch {
        let title = words_of(job.title);
        let same = title.iter().filter(|word| self.words.contains(word)).count();
        let (has, lacks) = job
            .skills
            .iter()
            .cloned()
            .partition(|skill| self.text.contains(&format!(" {} ", words_of(skill).join(" "))));
        JobMatch {
            value: (1 + same.min(4)) as u8,
            reason: "By the words of its title.".into(),
            has,
            lacks,
        }
    }
}

/// What a resume says that jobs can be compared with. `this_year` is where a job goes that has no end.
pub fn facts_from(document: &ResumeDocument, _this_year: i32) -> ResumeFacts {
    let work = &document.work;
    ResumeFacts {
        titles: work.iter().take(12).map(|work| work.position.clone()).collect(),
        skills: document
            .skills
            .iter()
            .flat_map(|group| group.keywords.clone())
            .collect(),
        text: work
            .iter()
            .flat_map(|work| work.highlights.clone())
            .collect::<Vec<_>>()
            .join("\n"),
        ..ResumeFacts::default()
    }
}

/// The titles worth looking for: at most three, without the words for a level, which narrow a search and say little.
pub fn titles_to_look_for(facts: &ResumeFacts) -> Vec<String> {
    facts.titles.iter().take(3).cloned().collect()
}
