//! The search that a resume makes: what the person works as, and where they live.
use contract::{ResumeFacts, Visitor};
use matching::titles_to_look_for;
use rules::search::Wanted;
use server::jobs::place_to_look_in;

pub fn search_for(facts: &ResumeFacts, visitor: &Visitor) -> Wanted {
    let place = place_to_look_in(facts, visitor);
    Wanted::from_resume(titles_to_look_for(facts), place.map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::Workplace;
    use server::jobs::find_place;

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
            (Some("Austin, TX"), Some("US"), None, "Texas"),
            (Some("Austin, Texas, United States"), None, None, "Texas"),
            (Some("Toronto, Ontario"), Some("CA"), None, "Ontario"),
            (
                Some("Washington, DC, United States"),
                None,
                None,
                "District of Columbia",
            ),
            (Some("California"), None, None, "California"),
            (Some("Austin"), Some("US"), None, "United States"),
            // Two letters that are a city by themselves.
            (Some("New Orleans, LA"), Some("US"), None, "Louisiana"),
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
