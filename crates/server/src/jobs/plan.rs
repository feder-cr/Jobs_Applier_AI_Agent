//! The service answers one particular search at a time. A person wants several titles in several places, of a level or
//! two, so their wish becomes a list of searches, the most telling ones first.

use std::collections::HashSet;
use std::sync::LazyLock;

use contract::{Currency, Employment, Field, Level, Search, Sort, Workplace};
use regex::Regex;
use serde::{Deserialize, Serialize};

use super::catalog::written;
use super::places::{Where, find_place};
use crate::service::{
    CatalogEmploymentType, CatalogJob, CatalogJobsQuery, CatalogSort, JobType, RoleFamily, SalaryPeriod, Sponsorship,
    WorkplaceType,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Wish {
    #[serde(flatten)]
    pub search: Search,
    pub sort: Sort,
}

/// One search of the plan, and the words of its place when nobody here knows them.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Step {
    pub query: CatalogJobsQuery,
    pub unknown_place: Option<String>,
}

const ALL_LEVELS: [JobType; 4] = [
    JobType::MidLevel,
    JobType::Experienced,
    JobType::EntryLevel,
    JobType::Internship,
];
/// So many searches at most. What would make more of them is left to `fits`, which finds the same jobs, only slower.
const MOST: usize = 300;

fn way_of(way: Workplace) -> WorkplaceType {
    match way {
        Workplace::Remote => WorkplaceType::Remote,
        Workplace::Hybrid => WorkplaceType::Hybrid,
        Workplace::Onsite => WorkplaceType::Onsite,
    }
}

fn level_of(level: &Level) -> JobType {
    match level {
        Level::Mid => JobType::MidLevel,
        Level::Senior => JobType::Experienced,
        Level::Entry => JobType::EntryLevel,
        Level::Internship => JobType::Internship,
    }
}

fn employment_of(employment: &Employment) -> CatalogEmploymentType {
    match employment {
        Employment::FullTime => CatalogEmploymentType::FullTime,
        Employment::PartTime => CatalogEmploymentType::PartTime,
        Employment::Contract => CatalogEmploymentType::Contract,
    }
}

fn families_of(field: &Field) -> &'static [RoleFamily] {
    use RoleFamily::*;
    match field {
        Field::Software => &[SoftwareEngineering],
        Field::Data => &[DataScience, Data],
        Field::Product => &[ProductManagement],
        Field::Design => &[Design],
        Field::It => &[ItOperations],
        Field::Engineering => &[
            MechanicalEngineering,
            ElectricalEngineering,
            CivilEngineering,
            IndustrialEngineering,
            ChemicalEngineering,
        ],
        Field::Research => &[Research],
        Field::Marketing => &[Marketing],
        Field::Sales => &[Sales],
        Field::Operations => &[Operations, BusinessOperations],
        Field::People => &[HumanResources, PeopleOperations],
        Field::Finance => &[Finance],
        Field::Consulting => &[Consulting],
        Field::Legal => &[Legal],
        Field::Healthcare => &[Healthcare],
        Field::Education => &[Education],
    }
}

/// The field of a job, by its family at the service. None for the families that belong to no field.
pub(super) fn field_in(family: &RoleFamily) -> Option<Field> {
    let has = |field: &&Field| families_of(field).contains(family);
    Field::ALL.iter().find(has).copied()
}

pub(super) fn level_in(job_type: &JobType) -> Option<Level> {
    Level::ALL.iter().find(|level| level_of(level) == *job_type).copied()
}

/// All of them is the same as none: a job that does not say is wanted too.
pub(super) fn some<'a, T>(chosen: &'a [T], all: &[T]) -> &'a [T] {
    if chosen.len() < all.len() { chosen } else { &[] }
}

/// What they chose, in the words of the service.
struct Chosen {
    families: Vec<RoleFamily>,
    levels: Vec<JobType>,
    employments: Vec<CatalogEmploymentType>,
}

impl Chosen {
    fn of(search: &Search) -> Self {
        let levels = some(&search.level, Level::ALL).iter();
        let employments = some(&search.employment, Employment::ALL).iter();
        Self {
            families: search.field.iter().flat_map(families_of).cloned().collect(),
            levels: levels.map(level_of).collect(),
            employments: employments.map(employment_of).collect(),
        }
    }
}

/// A step, and how far it is from their first title in their first place, and so on. The nearest come first.
type Ranked = (usize, Step);

/// Every step once for each of the choices.
fn each<T>(steps: &mut Vec<Ranked>, choices: &[T], choose: impl Fn(&mut CatalogJobsQuery, &T)) {
    if choices.is_empty() || (choices.len() > 1 && steps.len() * choices.len() > MOST) {
        return;
    }
    let chosen = steps.iter().flat_map(|(order, step)| {
        choices.iter().enumerate().map(|(at, choice)| {
            let mut step = step.clone();
            choose(&mut step.query, choice);
            (*order + at, step)
        })
    });
    *steps = chosen.collect();
}

/// What the service is asked for when someone looks for this title. It reads a "|" as "or", and a title in the form for a man
/// is the one that most ads have.
fn words_for(title: &str) -> String {
    /// The most letters that it takes.
    const MOST: usize = 120;
    let both = matching::as_most_ads_say(title).map(|other| format!("{title} | {other}"));
    both.filter(|both| both.chars().count() <= MOST)
        .unwrap_or_else(|| title.to_owned())
}

pub(super) fn plan_of(Wish { search, sort }: &Wish) -> Vec<Step> {
    let mut steps: Vec<Ranked> = spots_of(search)
        .into_iter()
        .map(|spot| spot.step(search))
        .enumerate()
        .collect();
    let chosen = Chosen::of(search);
    each(&mut steps, &search.titles, |query, title| {
        query.q = Some(words_for(title));
        query.sort = Some(match sort {
            Sort::Relevance => CatalogSort::Relevance,
            Sort::Newest => CatalogSort::Newest,
        });
    });
    each(&mut steps, &pay_of(search), |query, (least, period)| {
        query.salary_min = Some(*least);
        query.salary_currency = Some(search.pay_currency.as_str().into());
        query.salary_period = Some(period.clone());
    });
    each(&mut steps, &search.company, |query, company| {
        query.company_name = Some(company.to_string());
    });
    each(&mut steps, &chosen.families, |query, family| {
        query.role_family = Some(family.clone());
    });
    each(&mut steps, &chosen.levels, |query, level| {
        query.job_type = Some(level.clone());
    });
    each(&mut steps, &chosen.employments, |query, employment| {
        query.employment_type = Some(employment.clone());
    });
    let mut plan = Vec::with_capacity(steps.len());
    for step in steps {
        if is_narrow(&step.1.query) {
            plan.push(step);
        } else {
            let mut levels = vec![step];
            each(&mut levels, &ALL_LEVELS, |query, level| {
                query.job_type = Some(level.clone());
            });
            plan.append(&mut levels);
        }
    }
    let mut known = HashSet::new();
    plan.retain(|(_, step)| known.insert(written(&step.query).to_lowercase()));
    plan.sort_by_key(|(order, _)| *order);
    plan.into_iter().map(|(_, step)| step).collect()
}

/// The service needs one of these in every search. Without any, all levels are read one after the other.
fn is_narrow(query: &CatalogJobsQuery) -> bool {
    [&query.q, &query.city, &query.state, &query.company_name]
        .iter()
        .any(|text| text.is_some())
        || query.role_family.is_some()
        || query.job_type.is_some()
}

/// Whether a job that was found is one they want. It knows what the service has no words for, and what the plan left out.
pub(super) fn fits(job: &CatalogJob, search: &Search) -> bool {
    /// Whether nothing was chosen, or this.
    fn among<T: PartialEq>(chosen: &[T], one: Option<&T>) -> bool {
        chosen.is_empty() || one.is_some_and(|one| chosen.contains(one))
    }
    let chosen = Chosen::of(search);
    let company = job.company_name.to_lowercase();
    !names(&job.title, &search.exclude)
        && !names(&job.company_name, &search.exclude_company)
        && (search.company.is_empty() || search.company.iter().any(|one| company.contains(&one.to_lowercase())))
        && among(&chosen.families, job.role_family.as_ref())
        && among(&chosen.levels, Some(&job.job_type))
        && among(&chosen.employments, job.employment_type.as_ref())
        && !(search.visa && job.sponsorship == Some(Sponsorship::NoSponsorship))
}

/// Whole words, so that "intern" does not leave out "Internal Auditor".
fn names(text: &str, unwanted: &[impl std::ops::Deref<Target = str>]) -> bool {
    static BETWEEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}+#]+").expect("the pattern is a constant"));
    let words = |text: &str| format!(" {} ", BETWEEN.replace_all(&text.to_lowercase(), " ").trim());
    let text = words(text);
    unwanted
        .iter()
        .map(|one| words(one))
        .any(|one| !one.trim().is_empty() && text.contains(&one))
}

const HOURS_A_YEAR: f64 = 2080.0;

/// The service compares pay of one currency and one period only, so what they want a year is asked for in two ways.
fn pay_of(search: &Search) -> Vec<(f64, SalaryPeriod)> {
    use Currency::{Aud, Cad, Gbp, Usd};
    if search.pay_from <= 0 {
        return Vec::new();
    }
    let a_year = search.pay_from as f64;
    // Where pay is often said by the hour. Elsewhere it is by the month.
    let otherwise = if matches!(search.pay_currency, Usd | Cad | Gbp | Aud) {
        ((a_year / HOURS_A_YEAR * 100.0).round() / 100.0, SalaryPeriod::Hourly)
    } else {
        ((a_year / 12.0).round(), SalaryPeriod::Monthly)
    };
    vec![(a_year, SalaryPeriod::Yearly), otherwise]
}

/// Where to look, and in which way of working.
#[derive(Clone)]
struct Spot {
    place: Where,
    way: Option<Workplace>,
    unknown: Option<String>,
}

impl Spot {
    fn step(self, search: &Search) -> Step {
        let Where {
            country, state, city, ..
        } = self.place;
        let query = CatalogJobsQuery {
            country: country.map(Into::into),
            state: state.map(Into::into),
            city: city.map(Into::into),
            workplace_type: self.way.map(way_of),
            can_apply: Some(true),
            posted_within_days: Some(search.posted_within_days),
            employer_h1b: search.visa.then_some(true),
            exclude_clearance: search.no_clearance.then_some(true),
            exclude_citizen_only: search.no_clearance.then_some(true),
            ..CatalogJobsQuery::default()
        };
        Step {
            query,
            unknown_place: self.unknown,
        }
    }

    /// Someone who named the whole country has its remote jobs already.
    fn is_all_of(&self, country: Option<&str>) -> bool {
        let Where { state, city, .. } = &self.place;
        let named = [self.place.country, *state, city.as_deref()];
        self.place.country == country && self.way.is_none() && named.iter().flatten().count() == 1
    }
}

/// A remote job is wanted wherever in the country it is offered, so "remote" looks in the countries of the places, and
/// the other ways in the places themselves.
fn spots_of(search: &Search) -> Vec<Spot> {
    let ways = some(&search.workplace, Workplace::ALL);
    let near: Vec<Option<Workplace>> = if ways.is_empty() {
        vec![None]
    } else {
        let near = ways.iter().filter(|way| **way != Workplace::Remote);
        near.copied().map(Some).collect()
    };
    let mut named: Vec<Spot> = search
        .places
        .iter()
        .map(|words| {
            let found = find_place(words);
            Spot {
                // What they ticked says more than a "remote" among the words of a place.
                way: (ways.is_empty() && found.place.remote).then_some(Workplace::Remote),
                place: found.place,
                unknown: (!found.known).then(|| words.clone()),
            }
        })
        .collect();
    if named.is_empty() {
        named.push(Spot {
            place: Where::default(),
            way: None,
            unknown: None,
        });
    }
    let in_way = |spot: &Spot, way: Option<Workplace>| Spot {
        way: way.or(spot.way),
        ..spot.clone()
    };
    let mut spots: Vec<Spot> = named
        .iter()
        .flat_map(|spot| near.iter().map(|way| in_way(spot, *way)))
        .collect();
    // `remote` is what was asked before there were ways of working. It counts only without them.
    let remote_too = if !ways.is_empty() {
        ways.contains(&Workplace::Remote)
    } else if !search.workplace.is_empty() {
        !search.places.is_empty()
    } else {
        search.remote
    };
    if !remote_too {
        return spots;
    }
    // Without a place, "remote jobs too" can only mean remote jobs.
    if search.places.is_empty() && ways.is_empty() {
        spots.clear();
    }
    let remote = Some(Workplace::Remote);
    if near.is_empty() {
        let unknown = named.iter().filter(|spot| spot.unknown.is_some());
        spots.extend(unknown.map(|spot| in_way(spot, remote)));
    }
    let mut seen = HashSet::new();
    for country in named.iter().map(|spot| spot.place.country) {
        if seen.insert(country) && !spots.iter().any(|spot| spot.is_all_of(country)) {
            spots.push(Spot {
                place: Where {
                    country,
                    ..Where::default()
                },
                way: remote,
                unknown: None,
            });
        }
    }
    spots
}

#[cfg(test)]
mod tests {
    use rules::search::empty_search;
    use serde_json::{Value, json};

    use super::*;
    use crate::service::twin::invented_job;

    fn wish(filters: Value) -> Wish {
        let mut all = json!({ "sort": "relevance" });
        for more in [json!(empty_search()), filters] {
            let more = more.as_object().unwrap().clone();
            all.as_object_mut().unwrap().extend(more);
        }
        serde_json::from_value(all).unwrap()
    }

    /// What a plan asks for, without what is the same in each of its searches.
    fn asked(filters: Value) -> Vec<Value> {
        let plain = |step: Step| {
            let mut query: Value = serde_json::from_str(&written(&step.query)).unwrap();
            let fields = query.as_object_mut().unwrap();
            assert_eq!(fields.remove("canApply"), Some(json!(true)));
            fields.remove("postedWithinDays");
            fields.remove("sort");
            query
        };
        plan_of(&wish(filters)).into_iter().map(plain).collect()
    }

    #[test]
    fn a_job_is_in_the_field_and_of_the_level_that_finds_it() {
        for field in Field::ALL {
            assert!(families_of(field).iter().all(|family| field_in(family) == Some(*field)));
        }
        for level in Level::ALL {
            assert_eq!(level_in(&level_of(level)), Some(*level));
        }
        assert_eq!(field_in(&RoleFamily::Other), None);
    }

    #[test]
    fn each_title_is_looked_for_in_each_place_the_first_ones_first() {
        assert_eq!(
            asked(json!({ "titles": ["Nurse", "Midwife"], "places": ["Austin, TX", "Germany"] })),
            [
                json!({ "q": "Nurse", "city": "Austin", "state": "TX", "country": "US" }),
                json!({ "q": "Midwife", "city": "Austin", "state": "TX", "country": "US" }),
                json!({ "q": "Nurse", "country": "DE" }),
                json!({ "q": "Midwife", "country": "DE" }),
            ]
        );
    }

    #[test]
    fn remote_adds_remote_jobs_in_the_same_countries_and_means_anywhere_without_a_place() {
        assert_eq!(
            asked(json!({ "titles": ["Nurse"], "places": ["Berlin"], "remote": true })),
            [
                json!({ "q": "Nurse", "city": "Berlin", "country": "DE" }),
                json!({ "q": "Nurse", "country": "DE", "workplaceType": "REMOTE" }),
            ]
        );
        assert_eq!(
            asked(json!({ "titles": ["Nurse"], "places": ["Germany"], "remote": true })),
            [json!({ "q": "Nurse", "country": "DE" })]
        );
        for places in [json!([]), json!(["remote"])] {
            assert_eq!(
                asked(json!({ "titles": ["Nurse"], "places": places, "remote": true })),
                [json!({ "q": "Nurse", "workplaceType": "REMOTE" })]
            );
        }
    }

    #[test]
    fn a_title_for_a_woman_is_looked_for_in_the_form_for_a_man_as_well() {
        let asks = |title: &str| asked(json!({ "titles": [title] }))[0]["q"].clone();
        assert_eq!(asks("Erzieherin"), "Erzieherin | Erzieher");
        assert_eq!(asks("Nurse"), "Nurse");
        // One that is too long with both goes alone.
        let long = format!("Projektleiterin {}", "x".repeat(60));
        assert_eq!(asks(&long), long);
    }

    #[test]
    fn without_a_title_a_city_is_enough_and_a_country_is_read_level_by_level() {
        assert_eq!(
            asked(json!({ "places": ["Berlin", "berlin"] })),
            [json!({ "city": "Berlin", "country": "DE" })]
        );
        let levels = asked(json!({ "places": ["Germany"] }));
        let levels: Vec<_> = levels.iter().map(|query| query["jobType"].as_str().unwrap()).collect();
        assert_eq!(levels, ["MID_LEVEL", "EXPERIENCED", "ENTRY_LEVEL", "INTERNSHIP"]);
        assert_eq!(asked(json!({})).len(), 4);
    }

    #[test]
    fn a_way_of_working_is_looked_for_in_the_places_and_remote_in_their_countries() {
        let whereabouts = |mut filters: Value| {
            filters["titles"] = json!(["Nurse"]);
            let mut queries = asked(filters);
            for query in &mut queries {
                query.as_object_mut().unwrap().remove("q");
            }
            queries
        };
        let all = ["remote", "hybrid", "onsite"];
        for (filters, queries) in [
            (
                json!({ "places": ["Berlin"], "workplace": ["remote"] }),
                vec![json!({ "country": "DE", "workplaceType": "REMOTE" })],
            ),
            (
                json!({ "places": ["Berlin"], "workplace": ["onsite", "remote"] }),
                vec![
                    json!({ "city": "Berlin", "country": "DE", "workplaceType": "ONSITE" }),
                    json!({ "country": "DE", "workplaceType": "REMOTE" }),
                ],
            ),
            (
                json!({ "workplace": ["hybrid"] }),
                vec![json!({ "workplaceType": "HYBRID" })],
            ),
            (
                json!({ "workplace": ["hybrid", "remote"] }),
                vec![
                    json!({ "workplaceType": "HYBRID" }),
                    json!({ "workplaceType": "REMOTE" }),
                ],
            ),
            // All of them is every job there is, also when `remote` was saved with it.
            (json!({ "workplace": all }), vec![json!({})]),
            (json!({ "workplace": all, "remote": true }), vec![json!({})]),
            // Beside a place it is also the remote ones of its country.
            (
                json!({ "places": ["Berlin"], "workplace": all }),
                whereabouts(json!({ "places": ["Berlin"], "remote": true })),
            ),
            // What was ticked says more than a word among the places.
            (
                json!({ "places": ["Remote, Germany"], "workplace": ["onsite"] }),
                vec![json!({ "country": "DE", "workplaceType": "ONSITE" })],
            ),
        ] {
            assert_eq!(whereabouts(filters.clone()), queries, "{filters}");
        }
        // A place nobody knows is still asked for, or nobody would hear that it is unknown.
        let plan = plan_of(&wish(
            json!({ "titles": ["Nurse"], "places": ["Atlantis"], "workplace": ["remote"] }),
        ));
        assert_eq!(plan[0].query.city.as_deref(), Some("Atlantis"));
        assert_eq!(plan[0].query.workplace_type, Some(WorkplaceType::Remote));
        assert_eq!(plan[0].unknown_place.as_deref(), Some("Atlantis"));
    }

    #[test]
    fn each_choice_is_a_search_of_its_own_and_all_of_them_are_the_same_as_none() {
        for (filters, queries) in [
            (
                json!({ "titles": ["Nurse"], "level": ["entry", "senior"], "employment": ["contract"] }),
                vec![
                    json!({ "q": "Nurse", "jobType": "ENTRY_LEVEL", "employmentType": "CONTRACT" }),
                    json!({ "q": "Nurse", "jobType": "EXPERIENCED", "employmentType": "CONTRACT" }),
                ],
            ),
            (
                json!({
                    "titles": ["Nurse"],
                    "level": ["internship", "entry", "mid", "senior"],
                    "employment": ["full_time", "part_time", "contract"],
                }),
                vec![json!({ "q": "Nurse" })],
            ),
            // A field, a company or a level is enough to look for: no title is needed then.
            (
                json!({ "field": ["data"] }),
                vec![json!({ "roleFamily": "DATA_SCIENCE" }), json!({ "roleFamily": "DATA" })],
            ),
            (
                json!({ "company": ["Harborlight"] }),
                vec![json!({ "companyName": "Harborlight" })],
            ),
            (json!({ "level": ["mid"] }), vec![json!({ "jobType": "MID_LEVEL" })]),
            (
                json!({ "titles": ["Nurse"], "visa": true, "noClearance": true }),
                vec![
                    json!({ "q": "Nurse", "employerH1b": true, "excludeClearance": true, "excludeCitizenOnly": true }),
                ],
            ),
        ] {
            assert_eq!(asked(filters.clone()), queries, "{filters}");
        }
    }

    #[test]
    fn pay_is_asked_for_a_year_and_by_the_hour_or_the_month_as_people_there_say_it() {
        assert_eq!(
            asked(json!({ "titles": ["Nurse"], "payFrom": 104_000, "payCurrency": "USD" })),
            [
                json!({ "q": "Nurse", "salaryMin": 104_000, "salaryCurrency": "USD", "salaryPeriod": "yearly" }),
                json!({ "q": "Nurse", "salaryMin": 50, "salaryCurrency": "USD", "salaryPeriod": "hourly" }),
            ]
        );
        let monthly = &asked(json!({ "titles": ["Nurse"], "payFrom": 60_000, "payCurrency": "EUR" }))[1];
        assert_eq!(
            (&monthly["salaryMin"], &monthly["salaryPeriod"]),
            (&json!(5000), &json!("monthly"))
        );
    }

    #[test]
    fn the_longest_wish_is_a_plan_of_a_few_hundred_searches_and_what_it_leaves_out_is_looked_at_here() {
        let words = |what: &str| (0..8).map(|at| format!("{what} {at}")).collect::<Vec<_>>();
        let everything = wish(json!({
            "titles": words("Nurse"),
            "places": words("Town"),
            "workplace": ["remote", "hybrid"],
            "field": ["data", "engineering"],
            "level": ["entry", "mid"],
            "employment": ["contract", "part_time"],
            "company": ["Harborlight", "Kiefernwerk"],
            "payFrom": 50_000,
        }));
        let plan = plan_of(&everything);
        assert!(plan.len() <= MOST, "{}", plan.len());
        assert!(plan.iter().all(|step| step.query.salary_min.is_some()));

        let job = |change: fn(&mut CatalogJob)| {
            let mut job: CatalogJob = serde_json::from_value(json!(invented_job("one"))).unwrap();
            job.role_family = Some(RoleFamily::Data);
            job.job_type = JobType::EntryLevel;
            job.employment_type = Some(CatalogEmploymentType::Contract);
            change(&mut job);
            fits(&job, &everything.search)
        };
        assert!(job(|_| {}));
        assert!(!job(|job| job.role_family = Some(RoleFamily::Sales)));
        assert!(!job(|job| job.role_family = None));
        assert!(!job(|job| job.job_type = JobType::Experienced));
        assert!(!job(|job| job.employment_type = Some(CatalogEmploymentType::FullTime)));
        assert!(!job(|job| job.employment_type = None));
        assert!(!job(|job| job.company_name = "Paper Lantern".into()));
    }
}
