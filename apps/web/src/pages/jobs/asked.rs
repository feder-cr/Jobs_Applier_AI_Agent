//! What the address asks for: a search, and a job that is open out of it. So both can be shared, loaded again and gone back
//! to.
use crate::address::{Query, once};
use crate::data::Refusal;
use crate::route::Route;
use contract::{JobPage, ListingId};
use dioxus::router::router;
use percent_encoding::percent_decode_str;
use rules::links::encoded;
use rules::next::PREPARE;
use rules::search::Wanted;
use serde::{Deserialize, Serialize};

/// The query of the search in the address, always written the same way. None is the search they saved.
pub type Search = Option<String>;

pub fn search_in(query: &str) -> Search {
    Wanted::read(query).map(|wanted| wanted.write())
}

pub fn job_in(query: &str) -> Option<ListingId> {
    let job = query.split('&').find_map(|part| part.strip_prefix("job="))?;
    let job = percent_decode_str(job).decode_utf8_lossy();
    (!job.is_empty()).then(|| ListingId::new(job))
}

/// What the address asks for now, which can be ahead of what is drawn. None once another page is there.
pub fn query_now() -> Option<String> {
    match router().current() {
        Route::Jobs { query } => Some(query.0),
        _ => None,
    }
}

pub fn at(search: &Search, job: Option<&ListingId>) -> Route {
    // A blank is written as a plus there, and the router wants it as a code.
    let search = search.as_ref().map(|search| search.replace('+', "%20"));
    let job = job.map(|job| format!("job={}", encoded(job.as_str())));
    let query: Vec<_> = search.into_iter().chain(job).collect();
    Route::Jobs {
        query: Query(query.join("&")),
    }
}

/// Whether they come to be asked about the job in the address: from signing up, or from setting up.
pub fn prepares(query: &str) -> bool {
    query.split('&').any(|part| part == PREPARE)
}

/// The way back to this job, with the question about it open, as everyone writes an address.
pub fn to_prepare(search: &Search, job: &ListingId) -> String {
    format!("{}&{PREPARE}", once(&at(search, Some(job)).to_string()))
}

/// One time that something is looked for. The same search can be asked for again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    pub search: Search,
    pub turn: u32,
}

/// An answer, and what it is the answer to: one that comes late is not taken for that of a newer search.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub asked: Asked,
    pub answer: Result<JobPage, Refusal>,
}

impl Found {
    pub fn to(&self, asked: &Asked) -> Option<Result<JobPage, Refusal>> {
        (self.asked == *asked).then(|| self.answer.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::address::{once, twice};

    /// As the router reads an address that someone typed or was sent.
    fn read(address: &str) -> (Search, Option<ListingId>) {
        let address = twice(address).unwrap_or_else(|| address.to_owned());
        let Ok(Route::Jobs { query }) = address.parse() else {
            panic!("{address} is not the page of jobs")
        };
        (search_in(&query.0), job_in(&query.0))
    }

    #[test]
    fn an_address_leads_to_the_same_search_and_job_however_often_it_is_read() {
        let job = ListingId::new("lst & 7%/ü+");
        let addresses = [
            "/jobs?title=R%26D+lead&place=S%C3%A3o+Paulo%2C+Brazil&exclude=100%25&postedWithinDays=7&sort=newest",
            "/jobs?title=C%2B%2B&title=C%23&postedWithinDays=30",
        ];
        for address in addresses {
            let (search, none) = read(address);
            assert_eq!(none, None);
            let ours = once(&at(&search, Some(&job)).to_string());
            assert_eq!(read(&ours), (search.clone(), Some(job.clone())), "{ours}");
            assert_eq!(read(&at(&search, None).to_string()), (search, None));
        }
        let (search, _) = read(addresses[0]);
        let wanted = Wanted::read(&search.unwrap_or_default()).expect("it names a search");
        assert_eq!(wanted.title, ["R&D lead"]);
        assert_eq!(wanted.place, ["São Paulo, Brazil"]);
        assert_eq!(wanted.filters.exclude, ["100%"]);
    }

    #[test]
    fn an_address_that_names_no_search_is_the_one_they_saved() {
        assert_eq!(read("/jobs"), (None, None));
        assert_eq!(read("/jobs?job=lst_1"), (None, Some(ListingId::new("lst_1"))));
        assert_eq!(read("/jobs?job=&utm_source=mail"), (None, None));
        assert_eq!(at(&None, None).to_string(), "/jobs");
    }

    #[test]
    fn whoever_comes_back_to_a_job_is_asked_about_it_once() {
        let job = ListingId::new("lst&1");
        for search in [None, Some("title=R%26D+lead&postedWithinDays=7".to_owned())] {
            let back = to_prepare(&search, &job);
            assert!(rules::next::asks_to_prepare(&back), "{back}");
            assert_eq!(rules::next::safe_next(&back).as_deref(), Some(&*back));
            assert_eq!(read(&back), (search.clone(), Some(job.clone())));
            let Route::Jobs { query } = at(&search, Some(&job)) else {
                panic!("it is the page of jobs")
            };
            assert!(!prepares(&query.0), "then the question has left the address");
        }
        assert!(prepares("job=lst_1&prepare=1"));
    }

    #[test]
    fn an_answer_to_an_older_search_is_none_to_this_one() {
        let asked = |search: &str, turn| Asked {
            search: Some(search.into()),
            turn,
        };
        let page = JobPage {
            jobs: vec![],
            next_cursor: None,
            unknown_places: vec![],
            from_elsewhere: false,
        };
        let found = Found {
            asked: asked("title=Baker", 0),
            answer: Ok(page),
        };
        assert!(found.to(&asked("title=Baker", 0)).is_some());
        assert!(found.to(&asked("title=Cook", 0)).is_none());
        assert!(
            found.to(&asked("title=Baker", 1)).is_none(),
            "it was asked for once more"
        );
    }
}
