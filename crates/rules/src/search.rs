//! What the job page is looking for: the saved search, or the one in its address, so that a search can be kept as a link.

use contract::{Currency, Employment, Field, JobSearch, Level, Search, Sort, Typed, Workplace, is_blank};
use std::borrow::Cow;
use url::form_urlencoded::{Serializer, parse};

/// A search as the job page has it. An empty list, 0 and false ask for nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub title: Vec<String>,
    pub place: Vec<String>,
    pub posted_within_days: i64,
    pub sort: Sort,
    pub filters: Filters,
}

/// What narrows a search beside its titles, places and days.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    pub workplace: Vec<Workplace>,
    pub level: Vec<Level>,
    pub employment: Vec<Employment>,
    pub field: Vec<Field>,
    pub pay_from: i64,
    /// Of no meaning while `pay_from` is 0.
    pub pay_currency: Currency,
    pub company: Vec<String>,
    pub exclude_company: Vec<String>,
    pub exclude: Vec<String>,
    pub visa: bool,
    pub no_clearance: bool,
}

pub const DAYS: [i64; 5] = [1, 3, 7, 14, 30];
/// How far back a search looks when its address does not say.
const ALL_DAYS: i64 = 30;

/// How many words a list takes, and how long one of them is at least and at most.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub words: usize,
    pub shortest: usize,
    pub longest: usize,
}

pub const TITLES: Limits = Limits {
    words: 8,
    shortest: 2,
    longest: 120,
};
pub const PLACES: Limits = Limits {
    words: 8,
    shortest: 2,
    longest: 120,
};
pub const EXCLUDED: Limits = Limits {
    words: 20,
    shortest: 1,
    longest: 60,
};
pub const COMPANIES: Limits = Limits {
    words: 5,
    shortest: 2,
    longest: 80,
};
pub const EXCLUDED_COMPANIES: Limits = Limits {
    words: 20,
    shortest: 2,
    longest: 80,
};

/// The search of someone who has not saved one.
pub fn empty_search() -> Search {
    Search {
        titles: vec![],
        places: vec![],
        remote: false,
        exclude: vec![],
        posted_within_days: 14,
        workplace: vec![],
        level: vec![],
        employment: vec![],
        field: vec![],
        pay_from: 0,
        pay_currency: Currency::Usd,
        company: vec![],
        exclude_company: vec![],
        visa: false,
        no_clearance: false,
    }
}

impl Wanted {
    /// For someone whose resume says these titles and who lives there: any job in that place and every remote one of its
    /// country, as far back as a search looks.
    pub fn from_resume(titles: Vec<String>, place: Option<String>) -> Self {
        let wanted = Self {
            title: titles,
            posted_within_days: ALL_DAYS,
            ..Self::saved(empty_search())
        };
        match place {
            Some(place) => Self {
                place: vec![place],
                ..wanted
            }
            .with_remote(),
            None => wanted,
        }
    }

    /// Whether nobody has said yet what to look for. Then there is a little of everything, the newest first. To look
    /// further back asks for nothing either, and to look at the last days alone does.
    pub fn is_for_nothing(&self) -> bool {
        let nothing = Self::saved(empty_search());
        let is_recent = self.posted_within_days < nothing.posted_within_days;
        let as_far_back = Self {
            posted_within_days: self.posted_within_days,
            ..nothing
        };
        !is_recent && *self == as_far_back
    }

    /// The search in the query of an address, or else the one that the page `opens` with, with this part of it changed.
    /// None when that changes nothing. The days that the page opens with are nobody's choice, so the first thing someone
    /// asks for is looked for as far back as a search looks. The days in an address stay.
    pub fn changed(query: &str, opens: &Self, part: impl FnOnce(&mut Self)) -> Option<Self> {
        let asked = Self::read(query);
        let is_first = asked.is_none() && opens.is_for_nothing();
        let mut wanted = asked.unwrap_or_else(|| opens.clone());
        let (days, before) = (wanted.posted_within_days, wanted.write());
        part(&mut wanted);
        if wanted.write() == before {
            return None;
        }
        if is_first && wanted.posted_within_days == days {
            wanted.posted_within_days = ALL_DAYS;
        }
        Some(wanted)
    }

    pub fn saved(search: Search) -> Self {
        let words = |words: Vec<Typed<2, 80>>| words.into_iter().map(Typed::into_string).collect();
        let wanted = Self {
            title: search.titles,
            place: search.places,
            posted_within_days: search.posted_within_days,
            sort: Sort::Relevance,
            filters: Filters {
                workplace: search.workplace,
                level: search.level,
                employment: search.employment,
                field: search.field,
                pay_from: search.pay_from,
                pay_currency: search.pay_currency,
                company: words(search.company),
                exclude_company: words(search.exclude_company),
                exclude: search.exclude,
                visa: search.visa,
                no_clearance: search.no_clearance,
            },
        };
        if search.remote { wanted.with_remote() } else { wanted }
    }

    /// "Remote jobs too" was a box of its own once, and is one still in the terminal and in old links. Beside a place it
    /// meant any job there and every remote one. Alone it could only mean remote jobs.
    fn with_remote(mut self) -> Self {
        if self.filters.workplace.is_empty() {
            let all = if self.place.is_empty() {
                &[Workplace::Remote]
            } else {
                Workplace::ALL
            };
            self.filters.workplace = all.to_vec();
        }
        self
    }

    /// What is saved of it. The order is not, and the terminal reads only the "remote" of the ways to work.
    pub fn to_save(&self) -> Search {
        let Filters {
            workplace,
            level,
            employment,
            field,
            ..
        } = self.filters.clone();
        Search {
            titles: self.title.clone(),
            places: self.place.clone(),
            remote: workplace.contains(&Workplace::Remote),
            exclude: self.filters.exclude.clone(),
            posted_within_days: self.posted_within_days,
            workplace,
            level,
            employment,
            field,
            pay_from: self.filters.pay_from,
            pay_currency: self.filters.pay_currency,
            company: typed(&self.filters.company),
            exclude_company: typed(&self.filters.exclude_company),
            visa: self.filters.visa,
            no_clearance: self.filters.no_clearance,
        }
    }

    /// The search in the query of an address, or None when it names none. What does not fit is left out, never an error,
    /// and takes nothing else with it.
    pub fn read(query: &str) -> Option<Self> {
        let given: Vec<_> = parse(query.as_bytes()).collect();
        let named = |(name, _): &(Cow<str>, Cow<str>)| NAMES.contains(&name.as_ref());
        given.iter().any(named).then(|| {
            let all = |name| {
                given
                    .iter()
                    .filter(move |(key, _)| key == name)
                    .map(|(_, value)| value.as_ref())
            };
            let first = |name| all(name).next().unwrap_or_default();
            let words = |name, limits: Limits| -> Vec<String> {
                let fits = |word: &str| (limits.shortest..=limits.longest).contains(&word.chars().count());
                let words = all(name).map(contract::trimmed).filter(|word| fits(word));
                words.take(limits.words).map(str::to_owned).collect()
            };
            let days = whole(first("postedWithinDays")).filter(|days| DAYS.contains(days));
            let pay = whole(first("payFrom")).filter(|pay| (0..=MOST_PAY).contains(pay));
            let wanted = Self {
                title: words("title", TITLES),
                place: words("place", PLACES),
                posted_within_days: days.unwrap_or(ALL_DAYS),
                sort: Sort::named(first("sort")).unwrap_or_default(),
                filters: Filters {
                    workplace: chosen(Workplace::ALL, Workplace::as_str, all("workplace")),
                    level: chosen(Level::ALL, Level::as_str, all("level")),
                    employment: chosen(Employment::ALL, Employment::as_str, all("employment")),
                    field: chosen(Field::ALL, Field::as_str, all("field")),
                    pay_from: pay.unwrap_or(0),
                    pay_currency: Currency::named(first("payCurrency")).unwrap_or_default(),
                    company: words("company", COMPANIES),
                    exclude_company: words("excludeCompany", EXCLUDED_COMPANIES),
                    exclude: words("exclude", EXCLUDED),
                    visa: first("visa") == "true",
                    no_clearance: first("noClearance") == "true",
                },
            };
            if first("remote") == "true" {
                wanted.with_remote()
            } else {
                wanted
            }
        })
    }

    /// The query of its address. The same search is the same address, whichever filter was ticked first.
    pub fn write(&self) -> String {
        let Filters {
            workplace,
            level,
            employment,
            field,
            ..
        } = &self.filters;
        let mut query = Serializer::new(String::new());
        let lists = [
            ("title", &self.title),
            ("place", &self.place),
            ("exclude", &self.filters.exclude),
            ("company", &self.filters.company),
            ("excludeCompany", &self.filters.exclude_company),
        ];
        for (name, words) in lists {
            query.extend_pairs(words.iter().map(|word| (name, word)));
        }
        query.extend_pairs(ticked(Workplace::ALL, workplace).map(|one| ("workplace", one.as_str())));
        query.extend_pairs(ticked(Level::ALL, level).map(|one| ("level", one.as_str())));
        query.extend_pairs(ticked(Employment::ALL, employment).map(|one| ("employment", one.as_str())));
        query.extend_pairs(ticked(Field::ALL, field).map(|one| ("field", one.as_str())));
        if self.filters.pay_from > 0 {
            query.append_pair("payFrom", &self.filters.pay_from.to_string());
            query.append_pair("payCurrency", self.filters.pay_currency.as_str());
        }
        for (name, on) in [("visa", self.filters.visa), ("noClearance", self.filters.no_clearance)] {
            if on {
                query.append_pair(name, "true");
            }
        }
        query.append_pair("postedWithinDays", &self.posted_within_days.to_string());
        if self.sort == Sort::Newest {
            query.append_pair("sort", self.sort.as_str());
        }
        query.finish()
    }

    /// What the server is asked. What asks for nothing is left out: an empty list would be read as "no such title".
    pub fn ask_for(&self) -> JobSearch {
        let Filters {
            workplace,
            level,
            employment,
            field,
            ..
        } = &self.filters;
        let pays = self.filters.pay_from > 0;
        JobSearch {
            title: some(typed(&self.title)),
            place: some(typed(&self.place)),
            exclude: some(typed(&self.filters.exclude)),
            workplace: some(workplace.clone()),
            level: some(level.clone()),
            employment: some(employment.clone()),
            field: some(field.clone()),
            pay_from: pays.then_some(self.filters.pay_from),
            pay_currency: pays.then_some(self.filters.pay_currency),
            company: some(typed(&self.filters.company)),
            exclude_company: some(typed(&self.filters.exclude_company)),
            visa: self.filters.visa.then_some(true),
            no_clearance: self.filters.no_clearance.then_some(true),
            posted_within_days: Some(self.posted_within_days),
            sort: Some(self.sort),
            limit: Some(50),
            remote: None,
            cursor: None,
        }
    }

    /// Whether both find the same jobs, in whatever order. The order is not kept with a search.
    pub fn finds_the_same(&self, other: &Self) -> bool {
        let unsorted = |wanted: &Self| {
            Self {
                sort: Sort::Relevance,
                ..wanted.clone()
            }
            .write()
        };
        unsorted(self) == unsorted(other)
    }
}

const NAMES: [&str; 16] = [
    "title",
    "place",
    "exclude",
    "company",
    "excludeCompany",
    "workplace",
    "level",
    "employment",
    "field",
    "visa",
    "noClearance",
    "payFrom",
    "payCurrency",
    "remote",
    "postedWithinDays",
    "sort",
];

/// The ones of `all` that are named, in the order of `all`.
fn chosen<'a, T: Copy>(all: &[T], name: fn(T) -> &'static str, given: impl Iterator<Item = &'a str>) -> Vec<T> {
    let given: Vec<_> = given.collect();
    all.iter().copied().filter(|one| given.contains(&name(*one))).collect()
}

fn ticked<'a, T: Copy + PartialEq>(all: &'static [T], ticked: &'a [T]) -> impl Iterator<Item = T> + use<'a, T> {
    all.iter().copied().filter(|one| ticked.contains(one))
}

fn typed<const MIN: usize, const MAX: usize>(words: &[String]) -> Vec<Typed<MIN, MAX>> {
    words.iter().filter_map(|word| Typed::new(word)).collect()
}

fn some<T>(list: Vec<T>) -> Option<Vec<T>> {
    (!list.is_empty()).then_some(list)
}

/// A whole number in an address, which someone may have written by hand: "7", " 7 " and "7.0" are the same.
fn whole(text: &str) -> Option<i64> {
    let number: f64 = contract::trimmed(text).parse().ok()?;
    (number.fract() == 0.0).then_some(number as i64)
}

const MOST_PAY: i64 = 100_000_000;

/// What someone typed as their pay a year: "80,000", "$80k", "80.000", "80,000.00", "1.2m". 0 when it says nothing.
pub fn pay_in(typed: &str) -> i64 {
    let Some(start) = typed.find(|one: char| one.is_ascii_digit() || is_apart(one)) else {
        return 0;
    };
    let said = &typed[start..];
    let run = said
        .find(|one: char| !one.is_ascii_digit() && !is_apart(one))
        .unwrap_or(said.len());
    let Some(last) = said[..run].rfind(|one: char| one.is_ascii_digit()) else {
        return pay_in(&said[run..]);
    };
    let (digits, after) = said.split_at(last + 1);
    let mut after = after.trim_start_matches(is_blank).chars();
    let unit = after
        .next()
        .map(|unit| unit.to_ascii_lowercase())
        .filter(|unit| matches!(unit, 'k' | 'm'));
    // "80000 monthly" is no 80,000 millions.
    let unit = unit.filter(|_| !after.next().is_some_and(|next| next.is_ascii_alphabetic()));

    let number: String = digits
        .chars()
        .filter(|one| !matches!(one, '\'' | '’') && !is_blank(*one))
        .collect();
    // One or two digits after the last point or comma are cents, or a part of a thousand. Three are thousands.
    let (whole, part) = match number.rsplit_once(['.', ',']) {
        Some((whole, part)) if part.len() <= 2 => (whole, part),
        _ => (number.as_str(), ""),
    };
    let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
    let said: f64 = format!("0{whole}.{part}0").parse().unwrap_or(0.0);
    let times = match unit {
        Some('m') => 1e6,
        // Nobody means 80 a year.
        None if said >= 1000.0 => 1.0,
        _ => 1000.0,
    };
    (said * times).round().min(MOST_PAY as f64) as i64
}

/// What people write between the digits of one number.
fn is_apart(one: char) -> bool {
    matches!(one, '.' | ',' | '\'' | '’') || is_blank(one)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    fn plain() -> Wanted {
        Wanted {
            title: vec![],
            place: vec![],
            posted_within_days: 7,
            sort: Sort::Relevance,
            filters: Filters::default(),
        }
    }

    #[test]
    fn a_resume_makes_a_search_for_its_titles_where_the_person_lives_and_for_remote_jobs() {
        let search = Wanted::from_resume(strings(&["Baker", "Cook"]), Some("France".into()));
        assert_eq!(
            (&search.title, &search.place),
            (&strings(&["Baker", "Cook"]), &strings(&["France"]))
        );
        assert_eq!(search.filters.workplace, Workplace::ALL);
        assert_eq!(search.posted_within_days, 30);
        assert_eq!(Wanted::read(&search.write()), Some(search));
        // Remote alone would leave out every job that has a place.
        let anywhere = Wanted::from_resume(strings(&["Baker"]), None);
        assert_eq!(anywhere.filters, Filters::default());
    }

    #[test]
    fn a_search_is_for_nothing_until_something_is_said_or_taken_away() {
        let nothing = Wanted::saved(empty_search());
        let since = |posted_within_days| Wanted {
            posted_within_days,
            ..nothing.clone()
        };
        assert!(nothing.is_for_nothing() && since(30).is_for_nothing());
        assert!(!since(7).is_for_nothing(), "that is a choice");
        assert!(
            !Wanted::saved(Search {
                titles: strings(&["Baker"]),
                ..empty_search()
            })
            .is_for_nothing()
        );
        assert!(
            !Wanted {
                sort: Sort::Newest,
                ..nothing
            }
            .is_for_nothing()
        );
    }

    #[test]
    fn the_days_that_nobody_chose_do_not_narrow_the_first_search() {
        let opens = Wanted::saved(empty_search());
        let after =
            |query: &str, part: fn(&mut Wanted)| Wanted::changed(query, &opens, part).map(|search| search.write());
        let title = after("", |wanted| wanted.title = strings(&["Baker"]));
        assert_eq!(title.as_deref(), Some("title=Baker&postedWithinDays=30"));
        let days = after("utm_source=mail", |wanted| wanted.posted_within_days = 7);
        assert_eq!(days.as_deref(), Some("postedWithinDays=7"));
        assert_eq!(after("", |wanted| wanted.posted_within_days = 14), None);

        // From here on the days are a choice of their own, also while there is no title beside them.
        let place = after("title=Baker&postedWithinDays=14", |wanted| {
            wanted.place = strings(&["Lyon"]);
        });
        assert_eq!(place.as_deref(), Some("title=Baker&place=Lyon&postedWithinDays=14"));
        let none = after("title=Baker&postedWithinDays=14", |wanted| wanted.title.clear());
        assert_eq!(none.as_deref(), Some("postedWithinDays=14"));
        let other = after("postedWithinDays=14", |wanted| wanted.title = strings(&["Cook"]));
        assert_eq!(other.as_deref(), Some("title=Cook&postedWithinDays=14"));
    }

    fn wanted() -> Wanted {
        Wanted {
            title: strings(&["Baker", "Pastry chef"]),
            place: strings(&["Lyon", "Côte d’Azur"]),
            posted_within_days: 7,
            sort: Sort::Newest,
            filters: Filters {
                workplace: vec![Workplace::Remote, Workplace::Hybrid],
                level: vec![Level::Entry, Level::Mid],
                employment: vec![Employment::FullTime],
                field: vec![Field::Operations, Field::Healthcare],
                pay_from: 32_000,
                pay_currency: Currency::Eur,
                company: strings(&["Maison Example"]),
                exclude_company: strings(&["Bakery & Co, Ltd"]),
                exclude: strings(&["night"]),
                visa: true,
                no_clearance: true,
            },
        }
    }

    #[test]
    fn a_search_survives_being_kept_as_a_link() {
        assert_eq!(Wanted::read(&wanted().write()), Some(wanted()));
        assert_eq!(Wanted::read(&plain().write()), Some(plain()));
        // The address of today, letter by letter, so that links people kept go on.
        assert_eq!(
            wanted().write(),
            "title=Baker&title=Pastry+chef&place=Lyon&place=C%C3%B4te+d%E2%80%99Azur&exclude=night&company=Maison+Example\
             &excludeCompany=Bakery+%26+Co%2C+Ltd&workplace=remote&workplace=hybrid&level=entry&level=mid\
             &employment=full_time&field=operations&field=healthcare&payFrom=32000&payCurrency=EUR&visa=true\
             &noClearance=true&postedWithinDays=7&sort=newest"
        );
    }

    #[test]
    fn a_search_survives_being_saved() {
        assert_eq!(
            Wanted::saved(wanted().to_save()),
            Wanted {
                sort: Sort::Relevance,
                ..wanted()
            }
        );
    }

    #[test]
    fn the_same_search_is_the_same_address_whichever_was_ticked_first() {
        let mut other = wanted();
        other.filters.workplace.reverse();
        other.filters.level.reverse();
        assert_eq!(other.write(), wanted().write());
    }

    #[test]
    fn an_address_without_a_search_opens_the_saved_one_and_not_an_empty_one() {
        assert_eq!(Wanted::read("job=job_1"), None);
    }

    #[test]
    fn what_does_not_fit_is_left_out_of_the_search_and_never_breaks_the_page() {
        let read = Wanted::read(
            "title=x&place=+&workplace=moon&level=mid&level=boss&payFrom=-5&payCurrency=XXX&company=a&visa=maybe\
             &remote=yes&postedWithinDays=9999&sort=salary",
        );
        let mut left = Wanted {
            posted_within_days: 30,
            ..plain()
        };
        left.filters.level = vec![Level::Mid];
        assert_eq!(read, Some(left));
        assert_eq!(Wanted::read("payFrom=lots").unwrap().filters.pay_from, 0);
        assert_eq!(Wanted::read("payFrom=1.5").unwrap().filters.pay_from, 0);
        let by_hand = Wanted::read("payFrom=+5e4&postedWithinDays=7.0").unwrap();
        assert_eq!((by_hand.filters.pay_from, by_hand.posted_within_days), (50_000, 7));
    }

    #[test]
    fn a_word_that_is_too_long_or_one_too_many_takes_none_of_the_others_with_it() {
        let long = "x".repeat(90);
        let read = Wanted::read(&format!("company=Northwind&company={long}&excludeCompany={long}")).unwrap();
        assert_eq!(read.filters.company, ["Northwind"]);
        assert!(read.filters.exclude_company.is_empty());
        let titles: Vec<_> = (0..9).map(|at| format!("Title {at}")).collect();
        let query = Serializer::new(String::new())
            .extend_pairs(titles.iter().map(|title| ("title", title)))
            .finish();
        assert_eq!(Wanted::read(&query).unwrap().title, titles[..8]);
    }

    #[test]
    fn the_boxes_take_as_many_and_as_long_words_as_the_contract_does() {
        let lists = [
            ("title", TITLES),
            ("place", PLACES),
            ("exclude", EXCLUDED),
            ("company", COMPANIES),
            ("excludeCompany", EXCLUDED_COMPANIES),
        ];
        for (
            name,
            Limits {
                words,
                shortest,
                longest,
            },
        ) in lists
        {
            let fits = |count: usize, length: usize| {
                contract::read::<JobSearch>(json!({ name: vec!["x".repeat(length); count] })).is_ok()
            };
            let found = [
                fits(words, longest),
                fits(words, shortest),
                fits(words + 1, longest),
                fits(words, longest + 1),
            ];
            assert_eq!(found, [true, true, false, false], "{name}");
            assert!(!fits(1, shortest - 1), "{name}");
        }
    }

    #[test]
    fn a_search_is_kept_already_when_only_its_order_is_another() {
        assert!(wanted().finds_the_same(&Wanted {
            sort: Sort::Relevance,
            ..wanted()
        }));
        let mut other = wanted();
        other.filters.level = vec![Level::Entry];
        assert!(!wanted().finds_the_same(&other));
    }

    #[test]
    fn pay_is_read_as_people_write_it() {
        let said = [
            ("80000", 80_000),
            ("80,000", 80_000),
            ("80.000", 80_000),
            ("80 000", 80_000),
            ("1\u{feff}250\u{feff}000", 1_250_000),
            ("80,000.00", 80_000),
            ("80.000,00", 80_000),
            ("80, 5", 80_500),
            ("$80k", 80_000),
            ("80 K", 80_000),
            ("87.5k", 87_500),
            ("1.2m", 1_200_000),
            ("1,250,000", 1_250_000),
            ("80k to 100k", 80_000),
            ("80000 monthly", 80_000),
            ("80", 80_000),
            ("a lot, or say 80k", 80_000),
            (",000", 0),
            ("0", 0),
            ("", 0),
            ("a lot", 0),
            ("a lot, really", 0),
            ("99999999999", 100_000_000),
        ];
        for (typed, pay) in said {
            assert_eq!(pay_in(typed), pay, "{typed}");
        }
    }

    #[test]
    fn remote_jobs_too_as_it_was_saved_before_there_were_filters() {
        let remote = |places: &[&str], workplace| {
            let search = Search {
                places: strings(places),
                workplace,
                remote: true,
                ..empty_search()
            };
            Wanted::saved(search).filters.workplace
        };
        assert_eq!(remote(&["Lyon"], vec![]), Workplace::ALL);
        assert_eq!(remote(&[], vec![]), [Workplace::Remote]);
        let two = vec![Workplace::Remote, Workplace::Hybrid];
        assert_eq!(remote(&["Lyon"], two.clone()), two);
        let read = Wanted::read("place=Lyon&remote=true&postedWithinDays=7").unwrap();
        assert_eq!(read.filters.workplace.len(), 3);
    }

    #[test]
    fn what_is_asked_of_the_server_fits_the_contract_without_what_asks_for_nothing() {
        let asked = json!(wanted().ask_for());
        assert!(contract::read::<JobSearch>(asked.clone()).is_ok());
        assert_eq!(
            (&asked["title"], &asked["level"], &asked["visa"]),
            (&json!(["Baker", "Pastry chef"]), &json!(["entry", "mid"]), &json!(true))
        );
        assert_eq!(
            json!(plain().ask_for()),
            json!({ "postedWithinDays": 7, "sort": "relevance", "limit": 50 })
        );
        assert_eq!(
            (&asked["payFrom"], &asked["payCurrency"]),
            (&json!(32_000), &json!("EUR"))
        );
        assert!(!plain().write().contains("pay"));
    }
}
