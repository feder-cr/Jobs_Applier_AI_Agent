//! What the page of jobs says and what it counts, apart from how it looks.
use contract::{ApplicationStatus, Currency, Employment, Field, Filter, Job, Level, MissingPart, WayOut, Workplace};
use rules::search::{DAYS, Filters, Wanted};
use rules::words::{Tone, number, plural, status_alone, workplace_name};
use ui::Fit;

/// As far back as there are jobs, so it leaves nothing out.
pub const ALL_DAYS: i64 = 30;
const _: () = assert!(DAYS[DAYS.len() - 1] == ALL_DAYS);

/// "18 jobs", and "50 or more jobs" while there is more to look through.
pub fn jobs_words(jobs: usize, more: bool) -> String {
    if more {
        format!("{} or more jobs", whole(jobs))
    } else {
        plural(jobs as i64, "job")
    }
}

fn whole(count: usize) -> String {
    number(count as i64)
}

/// The jobs in groups by how well they fit, the best first, and those nobody has judged at the end. In a group they stay
/// as they came. One group without a name when none was judged.
pub fn by_fit(jobs: Vec<Job>) -> Vec<(Option<Fit>, Vec<Job>)> {
    let mut groups: Vec<(Option<Fit>, Vec<Job>)> = Vec::new();
    for job in jobs {
        let fit = fit(&job);
        match groups.iter_mut().find(|(of, _)| *of == fit) {
            Some((_, group)) => group.push(job),
            None => groups.push((fit, vec![job])),
        }
    }
    // None is the least of all.
    groups.sort_by_key(|(fit, _)| std::cmp::Reverse(*fit));
    groups
}

/// Their own AI has read both, so its word counts before that of the rules.
pub fn fit(job: &Job) -> Option<Fit> {
    let value = job.score.as_ref().map(|score| score.value);
    value.or_else(|| Some(job.fit.as_ref()?.value)).map(Fit::of)
}

/// What stands beside a job someone applied to. How many questions are left is known only in the application. `is_going`
/// when its form was read and sent from this tab.
pub const fn state_words(status: ApplicationStatus, is_going: bool) -> (&'static str, Tone) {
    match status {
        _ if is_going => ("Sending", Tone::Working),
        ApplicationStatus::NeedsAnswers => ("Questions left", Tone::Waiting),
        status => status_alone(status),
    }
}

pub const fn level_name(level: Level) -> &'static str {
    match level {
        Level::Internship => "Internship",
        Level::Entry => "Entry",
        Level::Mid => "Mid",
        Level::Senior => "Senior",
    }
}

pub const fn employment_name(employment: Employment) -> &'static str {
    match employment {
        Employment::FullTime => "Full-time",
        Employment::PartTime => "Part-time",
        Employment::Contract => "Contract",
    }
}

pub const fn field_name(field: Field) -> &'static str {
    match field {
        Field::Software => "Software",
        Field::Data => "Data",
        Field::Product => "Product",
        Field::Design => "Design",
        Field::It => "IT",
        Field::Engineering => "Engineering",
        Field::Research => "Research",
        Field::Marketing => "Marketing",
        Field::Sales => "Sales",
        Field::Operations => "Operations",
        Field::People => "People and HR",
        Field::Finance => "Finance",
        Field::Consulting => "Consulting",
        Field::Legal => "Legal",
        Field::Healthcare => "Healthcare",
        Field::Education => "Education",
    }
}

pub fn days_words(days: i64) -> String {
    if days == 1 {
        "Last 24 hours".into()
    } else {
        format!("Last {days} days")
    }
}

/// Pay in few letters: "$120k", "€95.5k".
pub fn pay_words(pay: i64, currency: Currency) -> String {
    let sign = match currency {
        Currency::Usd => "$",
        Currency::Eur => "€",
        Currency::Gbp => "£",
        Currency::Cad => "CA$",
        Currency::Aud => "A$",
        Currency::Chf => "CHF ",
        Currency::Inr => "₹",
        Currency::Sgd => "S$",
    };
    let (unit, letter) = match pay {
        ..1000 => return format!("{sign}{pay}"),
        1000..1_000_000 => (1000, "k"),
        _ => (1_000_000, "M"),
    };
    let tenths = (pay * 10 + unit / 2) / unit;
    match tenths % 10 {
        0 => format!("{sign}{}{letter}", number(tenths / 10)),
        part => format!("{sign}{}.{part}{letter}", number(tenths / 10)),
    }
}

/// What each menu has in use, in the words of its button.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InUse {
    pub posted: Vec<String>,
    pub workplace: Vec<String>,
    pub level: Vec<String>,
    pub employment: Vec<String>,
    pub pay: Vec<String>,
    pub more: Vec<String>,
    /// How many menus leave something out.
    pub count: usize,
}

fn names<T: Copy>(chosen: &[T], name: fn(T) -> &'static str) -> Vec<String> {
    chosen.iter().map(|one| name(*one).to_owned()).collect()
}

/// Every way of working. Beside a place that leaves nothing out: it adds the remote jobs of the country.
fn is_remote_too(wanted: &Wanted) -> bool {
    !wanted.place.is_empty() && wanted.filters.workplace.len() == Workplace::ALL.len()
}

impl InUse {
    pub fn of(wanted: &Wanted) -> Self {
        if wanted.is_for_nothing() {
            // What the page opens with is nobody's filter.
            return Self::default();
        }
        let Filters {
            workplace,
            level,
            employment,
            field,
            ..
        } = &wanted.filters;
        let filters = &wanted.filters;
        let days = wanted.posted_within_days;
        let posted = (days < ALL_DAYS).then(|| days_words(days));
        let pay = (filters.pay_from > 0).then(|| pay_words(filters.pay_from, filters.pay_currency));

        let mut more = names(field, field_name);
        let companies = [
            ("At", &filters.company),
            ("Not at", &filters.exclude_company),
            ("Without", &filters.exclude),
        ];
        for (word, all) in companies {
            if !all.is_empty() {
                more.push(format!("{word} {}", all.join(", ")));
            }
        }
        for (word, on) in [("Visa", filters.visa), ("No clearance", filters.no_clearance)] {
            if on {
                more.push(word.into());
            }
        }
        let mut in_use = Self {
            posted: posted.into_iter().collect(),
            workplace: if is_remote_too(wanted) {
                vec!["Remote too".into()]
            } else {
                names(workplace, workplace_name)
            },
            level: names(level, level_name),
            employment: names(employment, employment_name),
            pay: pay.map(|pay| format!("From {pay}")).into_iter().collect(),
            more,
            count: 0,
        };
        let all = [
            &in_use.posted,
            &in_use.workplace,
            &in_use.level,
            &in_use.employment,
            &in_use.pay,
            &in_use.more,
        ];
        let used = all.into_iter().filter(|words| !words.is_empty()).count();
        in_use.count = used - usize::from(is_remote_too(wanted));
        in_use
    }

    pub fn is_any(&self) -> bool {
        self.count > 0 || !self.workplace.is_empty()
    }
}

/// The same titles and places, in the same order, with nothing left out.
pub fn all_cleared(wanted: &Wanted) -> Wanted {
    Wanted {
        posted_within_days: ALL_DAYS,
        filters: Filters {
            // Chosen again, it should still be there.
            pay_currency: wanted.filters.pay_currency,
            ..Filters::default()
        },
        ..wanted.clone()
    }
}

/// The search without one of its filters.
pub fn without(filter: Filter, wanted: &Wanted) -> Wanted {
    let mut less = wanted.clone();
    let filters = &mut less.filters;
    match filter {
        Filter::PayFrom => filters.pay_from = 0,
        Filter::Company => filters.company.clear(),
        Filter::Visa => filters.visa = false,
        Filter::Workplace => filters.workplace.clear(),
        Filter::Level => filters.level.clear(),
        Filter::Field => filters.field.clear(),
        Filter::Employment => filters.employment.clear(),
        Filter::PostedWithinDays => less.posted_within_days = ALL_DAYS,
        Filter::NoClearance => filters.no_clearance = false,
        Filter::ExcludeCompany => filters.exclude_company.clear(),
        Filter::Exclude => filters.exclude.clear(),
    }
    less
}

/// A way out of a search that found nothing, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WayWords {
    /// "Pay from €110k leaves out the most. Without it there are 9 jobs."
    pub best: String,
    /// "Let go of the pay"
    pub button: String,
    /// The same as one of several: what stands before the words that can be pressed, those, and what stands after them.
    pub line: [String; 3],
}

pub fn way_words(way: &WayOut, wanted: &Wanted) -> WayWords {
    let Filters {
        pay_from,
        pay_currency,
        company,
        ..
    } = &wanted.filters;
    let (is, jobs) = (
        if way.jobs == 1 && !way.more { "is" } else { "are" },
        jobs_words(way.jobs, way.more),
    );
    let days = wanted.posted_within_days;
    if way.without == Filter::PostedWithinDays {
        return WayWords {
            best: format!(
                "The {} leave out the most. With {ALL_DAYS} days there {is} {jobs}.",
                days_words(days).to_lowercase()
            ),
            button: format!("Look back {ALL_DAYS} days"),
            line: [
                "With jobs from ".into(),
                format!("the last {ALL_DAYS} days"),
                format!(" there {is} {jobs}."),
            ],
        };
    }
    let several = |one: &str, many: &str, count: usize| (if count == 1 { one } else { many }).to_owned();
    // What it is about, and how it stands in the search now.
    let (about, now) = match way.without {
        Filter::PayFrom => ("the pay", format!("Pay from {}", pay_words(*pay_from, *pay_currency))),
        Filter::Company => (
            if company.len() == 1 {
                "the company"
            } else {
                "the companies"
            },
            format!("Only {}", company.join(", ")),
        ),
        Filter::Visa => ("the visa", "Visa".into()),
        Filter::Workplace => (
            "the workplace",
            names(&wanted.filters.workplace, workplace_name).join(", "),
        ),
        Filter::Level => ("the level", names(&wanted.filters.level, level_name).join(", ")),
        Filter::Field => ("the field of work", names(&wanted.filters.field, field_name).join(", ")),
        Filter::Employment => (
            "the type",
            names(&wanted.filters.employment, employment_name).join(", "),
        ),
        Filter::NoClearance => ("the clearance", "No clearance".into()),
        Filter::ExcludeCompany => (
            "the companies",
            several(
                "A company left out",
                "Companies left out",
                wanted.filters.exclude_company.len(),
            ),
        ),
        Filter::Exclude => (
            "the words",
            several("A word left out", "Words left out", wanted.filters.exclude.len()),
        ),
        Filter::PostedWithinDays => ("the days", String::new()),
    };
    WayWords {
        best: format!("{now} leaves out the most. Without it there {is} {jobs}."),
        button: format!("Let go of {about}"),
        line: ["Without ".into(), now, format!(" there {is} {jobs}.")],
    }
}

/// What to try when nobody knows what leaves out the most.
pub fn advice(filters: usize) -> &'static str {
    if filters > 0 {
        "Try fewer filters, a shorter title, another place, or more days."
    } else {
        "Try a shorter title, another place, or more days."
    }
}

pub fn unknown_words(places: &[String]) -> Option<String> {
    let places = (!places.is_empty()).then(|| places.join(" or "))?;
    Some(format!(
        "No place here is called {places}. Try a city, a state or a country."
    ))
}

/// What comes before an application, as a title and a sentence. None when it can go.
pub fn first_words(missing: &[MissingPart], to_check: bool) -> Option<(&'static str, String)> {
    let look = "Many companies ask for your work and education in fields of their own. AIHawk read them from your \
                resume. Look over them once, and you can apply.";
    match missing {
        [] => to_check.then(|| ("One thing first", look.into())),
        [_] => Some(("One thing first", missing_words(missing))),
        _ => Some(("A few things first", missing_words(missing))),
    }
}

fn missing_words(missing: &[MissingPart]) -> String {
    let parts = missing.iter().map(|part| match part {
        MissingPart::Resume => "your resume",
        MissingPart::Details => "your details",
    });
    let parts = parts.collect::<Vec<_>>().join(" and ");
    format!("Before you can apply, AIHawk needs {parts}.")
}

/// One piece of a text that somebody else wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Title(String),
    List(Vec<String>),
    /// Its lines.
    Text(Vec<String>),
}

/// Plain text, set to be read: paragraphs, "- " lists, and a short line before a list as its title.
pub fn blocks(text: &str) -> Vec<Block> {
    let text = text.replace("\r\n", "\n");
    let parts: Vec<&str> = text
        .split("\n\n")
        .map(contract::trimmed)
        .filter(|part| !part.is_empty())
        .collect();
    let block = |(at, part): (usize, &&str)| {
        let lines: Vec<&str> = part.lines().collect();
        if lines.iter().all(|line| line.starts_with("- ")) {
            return Block::List(lines.iter().map(|line| line[2..].to_owned()).collect());
        }
        let is_title = lines.len() == 1
            && part.chars().count() < 60
            && parts.get(at + 1).is_some_and(|next| next.starts_with("- "));
        if is_title {
            Block::Title(part.strip_suffix(':').unwrap_or(part).to_owned())
        } else {
            Block::Text(lines.iter().map(|line| (*line).to_owned()).collect())
        }
    };
    parts.iter().enumerate().map(block).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::{JobMatch, ListingId, Score, Sort};
    use rules::search::empty_search;

    fn wanted(query: &str) -> Wanted {
        Wanted::read(query).expect("it names a search")
    }

    fn job(id: &str, score: Option<u8>) -> Job {
        Job {
            listing_id: ListingId::new(id),
            title: "Baker".into(),
            company: "Northwind".into(),
            logo: None,
            locations: vec![],
            workplace: None,
            employment: None,
            salary: None,
            posted_at: None,
            url: "https://example.com".into(),
            application: None,
            score: score.map(|value| Score {
                value,
                reason: String::new(),
            }),
            fit: None,
        }
    }

    #[test]
    fn the_number_of_jobs_says_when_there_is_more_to_look_through() {
        assert_eq!(jobs_words(1, false), "1 job");
        assert_eq!(jobs_words(18, false), "18 jobs");
        assert_eq!(jobs_words(50, true), "50 or more jobs");
        assert_eq!(jobs_words(1, true), "1 or more jobs");
        assert_eq!(jobs_words(1050, false), "1,050 jobs");
    }

    #[test]
    fn the_best_fits_come_first_and_what_nobody_judged_last() {
        let jobs = [
            ("a", None),
            ("b", Some(3)),
            ("c", Some(5)),
            ("d", Some(1)),
            ("e", Some(3)),
            ("f", Some(2)),
        ];
        let groups = by_fit(jobs.map(|(id, score)| job(id, score)).to_vec());
        let said: Vec<_> = groups
            .iter()
            .map(|(fit, jobs)| (*fit, jobs.iter().map(|job| job.listing_id.as_str()).collect::<String>()))
            .collect();
        let right = [
            (Some(Fit::VeryWell), "c"),
            (Some(Fit::InPart), "be"),
            (Some(Fit::Badly), "df"),
            (None, "a"),
        ];
        assert_eq!(said, right.map(|(fit, ids)| (fit, ids.to_owned())));
    }

    #[test]
    fn the_word_of_their_own_ai_counts_before_that_of_the_rules() {
        let by_rules = |value, score| Job {
            fit: Some(JobMatch {
                value,
                reason: String::new(),
                has: vec![],
                lacks: vec![],
            }),
            ..job("a", score)
        };
        assert_eq!(fit(&by_rules(5, None)), Some(Fit::VeryWell));
        assert_eq!(fit(&by_rules(5, Some(2))), Some(Fit::Badly));
        assert_eq!(fit(&job("a", None)), None);
    }

    #[test]
    fn pay_is_said_in_few_letters() {
        let said = |pay, currency| pay_words(pay, currency);
        assert_eq!(said(120_000, Currency::Usd), "$120k");
        assert_eq!(said(95_500, Currency::Eur), "€95.5k");
        assert_eq!(said(110_000, Currency::Eur), "€110k");
        assert_eq!(said(1_200_000, Currency::Inr), "₹1.2M");
        assert_eq!(said(800, Currency::Chf), "CHF 800");
    }

    #[test]
    fn a_filter_counts_once_however_much_is_chosen_in_it() {
        let in_use = InUse::of(&wanted(
            "title=Baker&place=Lyon&level=mid&level=senior&payFrom=90000&payCurrency=EUR&exclude=junior&visa=true\
             &postedWithinDays=3",
        ));
        assert_eq!(in_use.posted, ["Last 3 days"]);
        assert_eq!(in_use.level, ["Mid", "Senior"]);
        assert_eq!(in_use.pay, ["From €90k"]);
        assert_eq!(in_use.more, ["Without junior", "Visa"]);
        assert_eq!(in_use.count, 4);
        assert!(in_use.workplace.is_empty() && in_use.employment.is_empty());

        assert_eq!(InUse::of(&wanted("title=Baker&place=Lyon")), InUse::default());
        assert_eq!(InUse::of(&Wanted::saved(empty_search())), InUse::default());
        assert_eq!(InUse::of(&wanted("postedWithinDays=1")).posted, ["Last 24 hours"]);
    }

    #[test]
    fn every_way_of_working_beside_a_place_adds_jobs_and_is_no_filter() {
        let everywhere = "workplace=remote&workplace=hybrid&workplace=onsite";
        let in_use = InUse::of(&wanted(&format!("place=Lyon&{everywhere}")));
        assert_eq!(in_use.workplace, ["Remote too"]);
        assert_eq!(in_use.count, 0);
        assert!(in_use.is_any(), "it can be cleared all the same");
        assert_eq!(
            InUse::of(&wanted(everywhere)).workplace,
            ["Remote", "Hybrid", "On site"]
        );
    }

    #[test]
    fn to_clear_all_keeps_what_and_where_one_looks_for() {
        let all = "title=Baker&place=Lyon&exclude=night&company=Maison&excludeCompany=Bakery&workplace=remote&level=mid\
                   &employment=contract&field=sales&payFrom=9000&payCurrency=EUR&visa=true&noClearance=true\
                   &postedWithinDays=3&sort=newest";
        let cleared = all_cleared(&wanted(all));
        assert_eq!(InUse::of(&cleared), InUse::default());
        assert_eq!(
            cleared.write(),
            "title=Baker&place=Lyon&postedWithinDays=30&sort=newest"
        );
        assert_eq!(cleared.sort, Sort::Newest);
    }

    const EACH: [Filter; 11] = [
        Filter::PayFrom,
        Filter::Company,
        Filter::Visa,
        Filter::Workplace,
        Filter::Level,
        Filter::Field,
        Filter::Employment,
        Filter::PostedWithinDays,
        Filter::NoClearance,
        Filter::ExcludeCompany,
        Filter::Exclude,
    ];

    #[test]
    fn to_let_go_of_one_filter_leaves_the_others() {
        let mut search = wanted(
            "title=Baker&place=Lyon&exclude=night&company=Maison&excludeCompany=Bakery&workplace=remote&level=mid\
             &employment=contract&field=sales&payFrom=9000&payCurrency=EUR&visa=true&noClearance=true&postedWithinDays=3",
        );
        for filter in EACH {
            let less = without(filter, &search);
            assert_ne!(less.write(), search.write(), "{filter:?}");
            assert_eq!((&less.title, &less.place), (&search.title, &search.place));
            search = less;
        }
        assert_eq!(InUse::of(&search), InUse::default(), "each of them is one of these");
    }

    #[test]
    fn a_way_out_says_what_it_brings_back() {
        let search = wanted("place=Berlin&workplace=hybrid&payFrom=110000&payCurrency=EUR&postedWithinDays=7");
        let words = |without, jobs, more| way_words(&WayOut { without, jobs, more }, &search);
        let pay = words(Filter::PayFrom, 9, false);
        assert_eq!(
            pay.best,
            "Pay from €110k leaves out the most. Without it there are 9 jobs."
        );
        assert_eq!(pay.button, "Let go of the pay");
        assert_eq!(
            words(Filter::Workplace, 1, false).line.concat(),
            "Without Hybrid there is 1 job."
        );
        let days = words(Filter::PostedWithinDays, 50, true);
        assert_eq!(
            days.line.concat(),
            "With jobs from the last 30 days there are 50 or more jobs."
        );
        assert_eq!(days.button, "Look back 30 days");
        assert!(days.best.starts_with("The last 7 days leave out the most."));
    }

    #[test]
    fn what_cannot_be_found_or_is_missing_is_named() {
        let places = ["Atlantis".to_owned(), "Narnia".to_owned()];
        assert_eq!(
            unknown_words(&places).as_deref(),
            Some("No place here is called Atlantis or Narnia. Try a city, a state or a country.")
        );
        assert_eq!(unknown_words(&[]), None);
        assert_eq!(
            missing_words(&[MissingPart::Resume, MissingPart::Details]),
            "Before you can apply, AIHawk needs your resume and your details."
        );
        assert_eq!(
            missing_words(&[MissingPart::Details]),
            "Before you can apply, AIHawk needs your details."
        );
    }

    #[test]
    fn before_an_application_comes_what_is_missing_and_then_a_look_at_what_was_read() {
        let title = |missing: &[_], to_check| first_words(missing, to_check).map(|(title, _)| title);
        assert_eq!(title(&[], false), None);
        assert_eq!(title(&[], true), Some("One thing first"));
        assert_eq!(title(&[MissingPart::Details], true), Some("One thing first"));
        assert_eq!(
            title(&[MissingPart::Resume, MissingPart::Details], false),
            Some("A few things first")
        );
        assert!(first_words(&[], true).is_some_and(|(_, words)| words.contains("work and education")));
    }

    #[test]
    fn a_text_is_set_in_paragraphs_lists_and_titles() {
        let text = "We bake.\nEvery day.\n\nThe work:\n\n- Bread\n- Cake\n\n\n\nA short line\n\nWrite to us:";
        let lines = |lines: &[&str]| lines.iter().map(|line| (*line).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            blocks(text),
            [
                Block::Text(lines(&["We bake.", "Every day."])),
                Block::Title("The work".into()),
                Block::List(lines(&["Bread", "Cake"])),
                Block::Text(lines(&["A short line"])),
                Block::Text(lines(&["Write to us:"])),
            ]
        );
        assert_eq!(blocks(" \n\n "), []);
        assert_eq!(blocks("- "), [Block::Text(lines(&["-"]))]);
    }
}
