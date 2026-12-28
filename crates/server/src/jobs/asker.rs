//! Who asks for jobs, and so whose limits it counts against when an answer was not kept here from someone else's asking.
//! The narrow limits come first: a network that is over its own takes nothing from what all visitors share.

use contract::Visitor;
use serde_json::{Value, json};
use store::limits::{CountError, Limit, count_against, room_for, uncount};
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

    pub async fn count_search(&self, db: &Db) -> Result<(), CountError> {
        match self {
            Self::Person(person) => count_against(db, Limit::Search, person).await,
            Self::Visitor(network) => {
                let own = [Limit::VisitorSearch, Limit::VisitorSearchToday];
                count_visit(db, network, own, [Limit::VisitorsSearch, Limit::VisitorsSearchToday]).await
            }
        }
    }

    /// For a job that someone opened.
    pub async fn count_job(&self, db: &Db) -> Result<(), CountError> {
        match self {
            Self::Person(person) => count_against(db, Limit::Job, person).await,
            Self::Visitor(network) => {
                let own = [Limit::VisitorJob, Limit::VisitorJobToday];
                count_visit(db, network, own, [Limit::VisitorsJob, Limit::VisitorsJobToday]).await
            }
        }
    }

    /// How many of so many jobs may be read only to compare them. It takes nothing from the jobs a person opens, and
    /// leaves some of those that all visitors open.
    pub async fn room_to_compare(&self, db: &Db, wanted: usize) -> Result<usize, sqlx::Error> {
        let (who, all) = match self {
            Self::Person(person) => (person.to_string(), "people"),
            Self::Visitor(network) => (network.clone(), "visitors"),
        };
        let mut room = wanted;
        for (limit, who) in [
            (Limit::JobCompared, who.as_str()),
            (Limit::JobComparedToday, &who),
            (Limit::JobComparedByAll, all),
            (Limit::JobComparedByAllToday, all),
        ] {
            room = room_for(db, limit, who, room).await?;
        }
        if let Self::Visitor(_) = self {
            for limit in [Limit::VisitorsJob, Limit::VisitorsJobToday] {
                room = room_for(db, limit, ALL, room).await?;
            }
        }
        Ok(room)
    }
}

const ALL: &str = "all";

/// Each minute before its day, so that what the minute refuses does not use up the day.
async fn count_visit(db: &Db, network: &str, own: [Limit; 2], everyones: [Limit; 2]) -> Result<(), CountError> {
    for limit in own {
        count_against(db, limit, network).await?;
    }
    for limit in everyones {
        let counted = count_against(db, limit, ALL).await;
        if let Err(refused @ CountError::Over(_)) = counted {
            // It is not theirs that there were too many of all.
            for limit in own {
                uncount(db, limit, network).await?;
            }
            return Err(refused);
        }
        counted?;
    }
    Ok(())
}

/// For the lists that everyone in a country begins with, which are nobody's own search.
pub(super) async fn count_opening_search(db: &Db) -> Result<(), CountError> {
    for limit in [Limit::VisitorsSearch, Limit::OpeningSearchToday] {
        count_against(db, limit, ALL).await?;
    }
    Ok(())
}
