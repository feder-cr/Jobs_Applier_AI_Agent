//! Who asks for jobs, and so whose limits it counts against when an answer was not kept here from someone else's asking.

use contract::Visitor;
use serde_json::{Value, json};
use store::limits::{CountError, Limit, count_times, room_for, uncount_times};
use store::{Db, PersonId};
use uuid::Uuid;

use crate::people::Person;

/// All visitors are one customer of the service. Nobody has this id: Postgres makes those of people, all of version 4,
/// which this is not.
pub const VISITORS: PersonId = PersonId(Uuid::from_bytes(*b"aihawk's visitor"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Asker {
    Person(PersonId),
    /// Someone without an account, by their network.
    Visitor(String),
}

impl From<&Person> for Asker {
    fn from(person: &Person) -> Self {
        Self::Person(person.id)
    }
}

impl From<&Visitor> for Asker {
    fn from(visitor: &Visitor) -> Self {
        Self::Visitor(visitor.ip.clone())
    }
}

impl Asker {
    /// Who it is for the service, and who a list can be gone on with by.
    pub fn customer(&self) -> PersonId {
        match self {
            Self::Person(person) => *person,
            Self::Visitor(_) => VISITORS,
        }
    }

    /// The log knows people by their ids. Of a visitor it knows only that it was one.
    pub fn in_log(&self) -> Value {
        match self {
            Self::Person(person) => json!({ "person": person }),
            Self::Visitor(_) => json!({ "visitor": true }),
        }
    }

    /// What one page of so many jobs may cost, because everyone who searches here shares one limit for it. What a visitor's
    /// first page has no room for, such as their third title, comes with the next one.
    pub fn page_may_cost(&self, jobs: usize) -> PageCost {
        match self {
            Self::Person(_) => PageCost {
                searches: 4,
                more_for_few: 0,
                jobs: 4 * jobs,
            },
            Self::Visitor(_) => PageCost {
                searches: 2,
                more_for_few: 4,
                jobs,
            },
        }
    }

    /// What a search of theirs counts against.
    pub fn search_limits(&self) -> SearchLimits {
        match self {
            Self::Person(person) => SearchLimits {
                search: vec![(Limit::Search, person.to_string())],
                each_job: vec![(Limit::JobsFoundToday, person.to_string())],
            },
            Self::Visitor(network) => SearchLimits {
                search: vec![
                    (Limit::VisitorSearch, network.clone()),
                    (Limit::VisitorSearchToday, network.clone()),
                    (Limit::VisitorsSearch, ALL.into()),
                ],
                each_job: vec![
                    (Limit::VisitorJobsFoundToday, network.clone()),
                    (Limit::VisitorsJobsFoundToday, ALL.into()),
                ],
            },
        }
    }

    /// For a job that someone opened.
    pub async fn count_job(&self, db: &Db) -> Result<(), CountError> {
        let limits = match self {
            Self::Person(person) => vec![
                (Limit::Job, person.to_string()),
                (Limit::JobsFoundToday, person.to_string()),
            ],
            Self::Visitor(network) => vec![
                (Limit::VisitorJob, network.clone()),
                (Limit::VisitorJobToday, network.clone()),
                (Limit::VisitorsJob, ALL.into()),
                (Limit::VisitorsJobToday, ALL.into()),
            ],
        };
        count_all(db, limits.iter().map(|limit| (limit, 1)).collect()).await
    }

    /// How many of so many jobs may be read only to compare them. It takes nothing from the jobs a person opens, and
    /// leaves some of those that all visitors open.
    pub async fn room_to_compare(&self, db: &Db, wanted: usize) -> Result<usize, sqlx::Error> {
        let (who, all) = match self {
            Self::Person(person) => (person.to_string(), "people"),
            Self::Visitor(network) => (network.clone(), "visitors"),
        };
        let mut limits = vec![
            (Limit::JobCompared, who.as_str()),
            (Limit::JobComparedToday, &who),
            (Limit::JobComparedByAll, all),
            (Limit::JobComparedByAllToday, all),
        ];
        if let Self::Visitor(_) = self {
            limits.extend([(Limit::VisitorsJob, ALL), (Limit::VisitorsJobToday, ALL)]);
        }
        let mut room = wanted;
        let mut counted = Vec::with_capacity(limits.len());
        for (limit, who) in limits {
            counted.push((limit, who, room));
            room = room_for(db, limit, who, room).await?;
        }
        for (limit, who, times) in counted.into_iter().filter(|(.., times)| *times > room) {
            uncount_times(db, limit, who, as_count(times - room)).await?;
        }
        Ok(room)
    }
}

const ALL: &str = "all";

pub(super) struct PageCost {
    pub searches: usize,
    /// When those found next to nothing that is wanted, so that nobody hears that there is nothing while one of their titles
    /// was not looked for. A resume has up to three, and each is looked for near its owner and as a remote job.
    pub more_for_few: usize,
    /// How many jobs the service gives for it, whether they are shown or not. While there is little to show, each round
    /// of searches has as many.
    pub jobs: usize,
}

/// A limit, and whom it holds for.
type Of = (Limit, String);

/// What a search counts against for itself, and for each job that it brings.
pub(super) struct SearchLimits {
    search: Vec<Of>,
    each_job: Vec<Of>,
}

impl SearchLimits {
    /// For the lists that everyone in a country begins with, which are nobody's own search.
    pub fn of_opening_lists() -> Self {
        Self {
            search: vec![(Limit::OpeningSearch, ALL.into())],
            each_job: vec![(Limit::OpeningJobsFoundToday, ALL.into())],
        }
    }

    /// Before the service is asked, with as many jobs as it may bring: so those who search at the same moment do not get
    /// more together than there is.
    pub async fn count(&self, db: &Db, most: usize) -> Result<(), CountError> {
        let search = self.search.iter().map(|limit| (limit, 1));
        let jobs = self.each_job.iter().map(|limit| (limit, as_count(most)));
        count_all(db, search.chain(jobs).collect()).await
    }

    /// The jobs that it did not bring after all.
    pub async fn give_back(&self, db: &Db, jobs: usize) -> Result<(), sqlx::Error> {
        for (limit, who) in &self.each_job {
            uncount_times(db, *limit, who, as_count(jobs)).await?;
        }
        Ok(())
    }
}

/// Against all of these or, when one of them refuses, against none: then nothing is asked for, and nobody pays for it. The
/// narrow ones come first, so that people hear of a limit of their own before one that they share.
async fn count_all(db: &Db, limits: Vec<(&Of, i32)>) -> Result<(), CountError> {
    for (at, ((limit, who), times)) in limits.iter().enumerate() {
        let counted = count_times(db, *limit, who, *times).await;
        if let Err(CountError::Over(_)) = counted {
            for ((limit, who), times) in &limits[..=at] {
                uncount_times(db, *limit, who, *times).await?;
            }
        }
        counted?;
    }
    Ok(())
}

/// Never more than a page or two of them.
fn as_count(jobs: usize) -> i32 {
    i32::try_from(jobs).unwrap_or(i32::MAX)
}
