//! The search that a resume makes: what the person works as, and where they live.
use contract::{ResumeFacts, Visitor};
use matching::titles_to_look_for;
use rules::search::Wanted;
use server::jobs::{Where, country_name, find_place};

/// As wide as a continent: a job at the other end of it is far from anyone.
const WIDE: [&str; 2] = ["US", "CA"];

pub fn search_for(facts: &ResumeFacts, visitor: &Visitor) -> Wanted {
    let written = facts.place.as_deref().unwrap_or_default();
    let home = find_place(written);
    let known = home.known.then_some(home.place.country).flatten();
    let country = known.or(facts.country.as_deref()).or(visitor.country.as_deref());
    let place = state_in(written).or_else(|| country_name(country?));
    Wanted::from_resume(titles_to_look_for(facts), place.map(str::to_owned))
}

/// The state in a place such as "Austin, TX" or "Austin, Texas, United States", where a search for its two letters alone
/// finds it: "LA" is Los Angeles to everyone.
fn state_in(place: &str) -> Option<&'static str> {
    let found = |words: &str| Some(find_place(words).place).filter(|found| found.state.is_some());
    // What stands first is a city, and one can be called like a state: "Washington, DC".
    let home = found(place).or_else(|| place.split(',').skip(1).find_map(found))?;
    let state = home
        .state
        .filter(|_| home.country.is_some_and(|country| WIDE.contains(&country)))?;
    let around = Where {
        city: None,
        remote: false,
        ..home
    };
    (find_place(state).place == around).then_some(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Workplace;

    fn search(place: Option<&str>, country: Option<&str>, network: Option<&str>) -> Wanted {
        let facts = ResumeFacts {
            titles: vec!["Baker".into()],
            place: place.map(str::to_owned),
            country: country.map(str::to_owned),
            ..ResumeFacts::default()
        };
        let visitor = Visitor {
            ip: "192.0.2.1".into(),
            country: network.map(str::to_owned),
        };
        search_for(&facts, &visitor)
    }

    #[test]
    fn a_resume_is_looked_for_where_the_person_can_work() {
        for (place, country, network, expected) in [
            // The whole country where it is small enough, and the state where it is not.
            (Some("Lyon, France"), Some("FR"), Some("US"), "France"),
            (Some("Austin, TX"), Some("US"), None, "TX"),
            (Some("Austin, Texas, United States"), None, None, "TX"),
            (Some("Toronto, Ontario"), Some("CA"), None, "ON"),
            (Some("Washington, DC, United States"), None, None, "DC"),
            (Some("California"), None, None, "CA"),
            (Some("Austin"), Some("US"), None, "United States"),
            // Two letters that everyone reads as a city.
            (Some("New Orleans, LA"), Some("US"), None, "United States"),
            // A place nobody knows, and none.
            (Some("Unterdorf"), Some("CH"), Some("DE"), "Switzerland"),
            (Some("Unterdorf"), None, Some("DE"), "Germany"),
            (None, None, Some("DE"), "Germany"),
        ] {
            let search = search(place, country, network);
            assert_eq!(search.place, [expected], "{place:?}");
            assert_eq!(search.title, ["Baker"]);
            assert_eq!(search.filters.workplace, Workplace::ALL, "and remote");
            assert!(find_place(expected).known);
        }
    }

    #[test]
    fn without_any_place_it_is_looked_for_everywhere() {
        let search = search(None, None, None);
        assert!(search.place.is_empty() && search.filters.workplace.is_empty());
    }
}
