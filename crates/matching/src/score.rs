//! What a job is worth: points from 0 to 100, one of five values, and the words that say why. The README explains the
//! weights.

use crate::career::{Close, Fit, Work};
use crate::place::Distance;
use crate::skills::{Answer, Asked};
use crate::title::Sure;
use contract::JobMatch;

/// The least points of each value, from 1 to 5.
const LEAST: [i32; 5] = [0, 26, 46, 68, 84];

const MOST_POINTS: i32 = 100;

/// How a job compares with a resume, before that is worth anything.
#[derive(Debug)]
pub struct Compared {
    pub close: Close,
    /// How sure it is which work the title of the job means.
    pub sure: Sure,
    pub title: Words,
    /// False when its title says little without the subject, as "researcher" does, and nothing says that this one is theirs.
    pub is_of_their_subject: bool,
    pub level: Fit,
    pub skills: Vec<Asked>,
    pub distance: Distance,
}

/// What the resume says to the words of a job's title that say more than which work it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Words {
    /// There are none: "Accountant".
    None,
    Known,
    New,
    /// It names a tool or a language they know: "Java developer".
    KnownTool,
    /// It names one they do not know.
    NewTool,
}

/// The same work in all, which leaves room for what else counts.
const POINTS_FOR_THE_SAME_WORK: f32 = 80.0;

impl Compared {
    /// How well the job fits, from 0 to 100. A job that can be worth no more than a 3 has the points of a 3 at most, and
    /// what it has above that still puts it before others that have less.
    pub fn points(&self) -> i32 {
        let points = self.for_work() + self.for_title() + self.for_level() + self.for_skills() + self.for_distance();
        let points = points.clamp(0, MOST_POINTS);
        let most = usize::from(self.most());
        match LEAST.get(most) {
            Some(next) if points > LEAST[most - 1] => {
                let least = LEAST[most - 1];
                least + (points - least) * (next - 1 - least) / (MOST_POINTS - least)
            }
            _ => points,
        }
    }

    fn for_work(&self) -> i32 {
        // A guess is worth less than a name.
        let certainty = if matches!(self.sure, Sure::Guessed | Sure::Torn) {
            0.92
        } else {
            1.0
        };
        (self.close.total() * certainty * POINTS_FOR_THE_SAME_WORK) as i32
    }

    fn for_title(&self) -> i32 {
        match self.title {
            Words::None => 2,
            Words::Known => 3,
            Words::New => -3,
            // "Java developer" is all the work of a "software developer" who knows Java, and not a part of it.
            Words::KnownTool if self.close.is_part() => 10,
            Words::KnownTool => 5,
            // A title that names a tool is for people who know it.
            Words::NewTool => -16,
        }
    }

    fn for_level(&self) -> i32 {
        match self.level {
            Fit::Right => 3,
            Fit::Unknown => 0,
            Fit::Above(1) => -9,
            Fit::Above(2) | Fit::ToLead => -24,
            Fit::Above(_) => -40,
            Fit::Below(1) => -7,
            Fit::Below(2) | Fit::NotToLead => -20,
            Fit::Below(_) => -35,
        }
    }

    fn for_skills(&self) -> i32 {
        const NEITHER_GOOD_NOR_BAD: f32 = 0.4;
        let points = |share: f32| ((share - NEITHER_GOOD_NOR_BAD) * 40.0).clamp(-15.0, 12.0) as i32;
        self.share_of_skills().map_or(0, points)
    }

    fn for_distance(&self) -> i32 {
        match self.distance {
            Distance::SameCity => 5,
            Distance::SameRegion => 4,
            Distance::Remote => 3,
            Distance::SameCountry | Distance::RemoteElsewhere => 1,
            Distance::Unknown => 0,
            Distance::Abroad => -12,
        }
    }

    /// The highest value it can have, whatever else fits.
    fn most(&self) -> u8 {
        let by_work = match (self.close.work, self.sure) {
            (Work::Other, _) => 1,
            (Work::Line, _) => 2,
            (Work::Unknown, _) | (_, Sure::Torn) => 3,
            _ if !self.is_of_their_subject => 3,
            (Work::Close | Work::Earlier | Work::Left | Work::CloseToLeft, _) | (_, Sure::Guessed | Sure::Unknown) => 4,
            (Work::Same, Sure::Named) => 5,
        };
        let by_level = match self.level {
            Fit::Above(3..) | Fit::Below(3..) => 2,
            Fit::Above(2) | Fit::Below(2) | Fit::ToLead | Fit::NotToLead => 3,
            _ => 5,
        };
        let by_distance = if self.distance == Distance::Abroad { 4 } else { 5 };
        by_work.min(by_level).min(by_distance)
    }

    /// How much of what the job asks for the resume shows, from 0 to 1, by weight. A job that names two skills says less
    /// than one that names ten, so a few are taken with what is usual. Nothing when it names none.
    fn share_of_skills(&self) -> Option<f32> {
        const USUAL: f32 = 0.45;
        const COUNTED_AS: f32 = 1.5;
        let had = |asked: &Asked| match asked.answer {
            Answer::Has => asked.weight,
            Answer::Partly => asked.weight / 2.0,
            Answer::Lacks => 0.0,
        };
        let all: f32 = self.skills.iter().map(|asked| asked.weight).sum();
        if all == 0.0 {
            return None;
        }
        let had: f32 = self.skills.iter().map(had).sum();
        Some((had + USUAL * COUNTED_AS) / (all + COUNTED_AS))
    }

    /// One plain sentence that says what counted.
    fn reason(&self) -> String {
        const MOST_SKILLS: f32 = 0.7;
        const FEW_SKILLS: f32 = 0.3;
        let work = match (self.close.work, self.level) {
            (Work::Same | Work::Earlier | Work::Left, _) if !self.is_of_their_subject => "Close to your work",
            (Work::Same, Fit::Right) => "The same work and level as in your resume",
            (Work::Same, _) => "The same work as in your resume",
            (Work::Earlier | Work::Left, _) => "Work you did before",
            (Work::Close, _) => "Close to your work",
            (Work::CloseToLeft, _) => "Close to work you did before",
            (Work::Line, _) => "Other work in the same line as yours",
            (Work::Other, _) => return "Another kind of work than in your resume.".into(),
            (Work::Unknown, _) => return "The titles say too little to compare the work, so this is a guess.".into(),
        };
        let level = match self.level {
            Fit::Above(1) => Some("a step up from where you are"),
            Fit::Above(_) => Some("for someone with more years"),
            Fit::Below(1) => Some("a step below where you are"),
            Fit::Below(_) => Some("for someone with fewer years"),
            Fit::ToLead => Some("with a team to lead"),
            Fit::NotToLead => Some("without a team to lead"),
            Fit::Right | Fit::Unknown => None,
        };
        let subject = (!self.is_of_their_subject).then_some("in a subject that may not be yours");
        let share = self.share_of_skills();
        let is_new = self.title == Words::NewTool || share.is_some_and(|share| share < FEW_SKILLS);
        let is_new = is_new && !self.skills_with(Answer::Lacks).is_empty();
        let skills = is_new.then_some("with skills your resume does not show");
        let distance = (self.distance == Distance::Abroad).then_some("in another country");
        let buts: Vec<&str> = [level, subject, skills, distance].into_iter().flatten().collect();
        match buts[..] {
            [] if share.is_some_and(|share| share >= MOST_SKILLS) => {
                format!("{work}, and you have most of the skills it names.")
            }
            [] => format!("{work}."),
            [but] => format!("{work}, but {but}."),
            [ref first @ .., last] => format!("{work}, but {} and {last}.", first.join(", ")),
        }
    }

    pub fn judged(&self) -> JobMatch {
        JobMatch {
            value: value(self.points()),
            reason: self.reason(),
            has: self.skills_with(Answer::Has),
            lacks: self.skills_with(Answer::Lacks),
        }
    }

    /// The skills with this answer in the words of the job, the ones that tell most first.
    fn skills_with(&self, answer: Answer) -> Vec<String> {
        const MOST: usize = 8;
        let is_told = |asked: &&Asked| asked.answer == answer && (answer == Answer::Has || !asked.in_passing);
        let mut skills: Vec<&Asked> = self.skills.iter().filter(is_told).collect();
        skills.sort_by(|one, other| other.weight.total_cmp(&one.weight));
        skills.into_iter().take(MOST).map(|asked| asked.name.clone()).collect()
    }
}

fn value(points: i32) -> u8 {
    LEAST.iter().filter(|least| points >= **least).count() as u8
}
