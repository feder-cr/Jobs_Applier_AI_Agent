//! Who fits what: invented resumes and jobs, and the value of each pair.

use contract::{Field, JobMatch, Level, ResumeFacts, Workplace};
use matching::{Matcher, Opening};

fn texts(all: &[&str]) -> Vec<String> {
    all.iter().map(|&one| one.into()).collect()
}

fn facts(titles: &[&str], years: i64, skills: &[&str]) -> ResumeFacts {
    ResumeFacts {
        titles: texts(titles),
        skills: texts(skills),
        years: Some(years),
        place: Some("Austin, TX".into()),
        country: Some("US".into()),
        ..ResumeFacts::default()
    }
}

fn software() -> ResumeFacts {
    let skills = ["Go", "Python", "PostgreSQL", "Kubernetes", "AWS", "Kafka"];
    facts(&["Senior Backend Engineer", "Software Engineer"], 9, &skills)
}

fn nurse() -> ResumeFacts {
    facts(
        &["Registered Nurse, Emergency", "Staff Nurse"],
        7,
        &["Triage", "Wound care", "IV therapy", "Epic"],
    )
}

fn barista() -> ResumeFacts {
    facts(
        &["Barista"],
        2,
        &["Espresso", "latte art", "cash handling", "food safety"],
    )
}

fn accountant() -> ResumeFacts {
    let skills = ["GAAP", "month-end close", "QuickBooks", "NetSuite", "Excel"];
    facts(&["Senior Accountant", "Staff Accountant"], 8, &skills)
}

fn value(resume: &ResumeFacts, title: &str) -> u8 {
    fit(
        resume,
        &Opening {
            title,
            ..Opening::default()
        },
    )
    .value
}

fn fit(resume: &ResumeFacts, job: &Opening) -> JobMatch {
    Matcher::new(resume).compare(job)
}

/// Only by the title, which is all that is known of many jobs.
#[test]
fn a_title_says_who_fits() {
    let people = [software(), nurse(), barista(), accountant()];
    let table = [
        ("Senior Backend Engineer", [5, 1, 1, 1]),
        ("Senior Software Developer (Go)", [5, 1, 1, 1]),
        ("Senior Softwareentwickler (m/w/d)", [4, 1, 1, 1]),
        ("Backend Engineering Intern", [2, 1, 1, 1]),
        ("Frontend Developer", [3, 1, 1, 1]),
        ("Director of Engineering", [2, 1, 1, 1]),
        ("Mechanical Engineer", [1, 1, 1, 1]),
        ("Sales Engineer", [1, 1, 1, 1]),
        ("Registered Nurse - ICU - Night Shift", [1, 4, 1, 1]),
        ("RN", [1, 5, 1, 1]),
        ("Infirmière diplômée d'État H/F", [1, 5, 1, 1]),
        ("Licensed Practical Nurse", [1, 3, 1, 1]),
        ("Nurse Recruiter", [1, 1, 1, 1]),
        ("Barista / Cashier", [1, 1, 5, 1]),
        ("Coffee Shop Team Member", [1, 1, 5, 1]),
        ("Cook", [1, 1, 2, 1]),
        ("Senior Accountant", [1, 1, 1, 5]),
        ("Buchhalter (m/w/d)", [1, 1, 1, 4]),
        ("Junior Accountant", [1, 1, 1, 3]),
        ("Bookkeeper", [1, 1, 1, 3]),
        ("Accounting Software Engineer", [4, 1, 1, 1]),
    ];
    let found = table.map(|(title, _)| (title, people.each_ref().map(|person| value(person, title))));
    assert_eq!(found, table);
}

#[test]
fn the_field_of_a_job_says_which_of_two_meanings_its_title_has() {
    let titled = |resume: &ResumeFacts, title, field| {
        let job = Opening {
            title,
            field,
            ..Opening::default()
        };
        fit(resume, &job).value
    };
    let (accountant, software) = (accountant(), facts(&["Senior Software Engineer"], 9, &[]));
    assert_eq!(titled(&accountant, "Account Executive", Some(Field::Finance)), 4);
    assert_eq!(titled(&accountant, "Account Executive", Some(Field::Sales)), 1);
    assert_eq!(titled(&accountant, "Account Executive", None), 3);
    assert_eq!(titled(&software, "Senior Engineer", Some(Field::Software)), 5);
    assert_eq!(titled(&software, "Senior Engineer", Some(Field::Education)), 1);
    // What the other word of the title means here is a guess.
    assert_eq!(titled(&software, "Senior Orchard Engineer", Some(Field::Software)), 4);
}

/// A backend job as it is with all that can be known of it.
fn backend_job<'a>(skills: &'a [String], places: &'a [String], countries: &'a [String]) -> Opening<'a> {
    Opening {
        title: "Backend Engineer",
        level: Some(Level::Senior),
        field: Some(Field::Software),
        workplace: Some(Workplace::Onsite),
        places,
        countries,
        skills,
        asks: "You have 5+ years of experience with services that many people rely on.",
    }
}

#[test]
fn what_fits_better_comes_first() {
    let (known, new) = (
        texts(&["Golang", "k8s", "Postgres"]),
        texts(&["Ruby on Rails", "Elixir", "Azure"]),
    );
    let (austin, berlin) = (texts(&["Austin, TX, United States"]), texts(&["Berlin, Germany"]));
    let (home, abroad) = (texts(&["US"]), texts(&["DE"]));
    let best = backend_job(&known, &austin, &home);
    let jobs = [
        best,
        Opening { skills: &[], ..best },
        Opening { skills: &new, ..best },
        Opening {
            title: "Data Engineer",
            ..best
        },
        Opening {
            places: &berlin,
            countries: &abroad,
            skills: &new,
            ..best
        },
        Opening {
            title: "Backend Engineering Intern",
            ..best
        },
        Opening {
            title: "Office Manager",
            field: Some(Field::Operations),
            ..best
        },
    ];
    let matcher = Matcher::new(&software());
    let points = jobs.map(|job| matcher.points(&job));
    assert!(points.is_sorted_by(|one, other| one > other), "{points:?}");
    assert_eq!(jobs.map(|job| matcher.compare(&job).value), [5, 5, 4, 4, 3, 2, 1]);
}

/// Whatever else fits: the skills, the level, the place.
#[test]
fn another_kind_of_work_is_never_worth_more_than_two() {
    let everything = texts(&["Go", "Python", "PostgreSQL", "Kubernetes", "AWS", "Kafka"]);
    let (austin, home) = (texts(&["Austin, TX, United States"]), texts(&["US"]));
    for title in [
        "Senior Recruiter",
        "Senior Registered Nurse",
        "Senior Sales Manager",
        "Senior Barista",
        "Senior Electrician",
    ] {
        let job = Opening {
            title,
            field: None,
            ..backend_job(&everything, &austin, &home)
        };
        let fit = fit(&software(), &job);
        assert!(fit.value <= 2, "{title}: {fit:?}");
        assert_eq!(fit.reason, "Another kind of work than in your resume.");
    }
}

#[test]
fn what_nobody_knows_counts_neither_way() {
    let matcher = Matcher::new(&software());
    let bare = Opening {
        title: "Senior Backend Engineer",
        ..Opening::default()
    };
    let points = matcher.points(&bare);
    assert_eq!(
        matcher.points(&Opening {
            level: Some(Level::Mid),
            ..bare
        }),
        points
    );
    assert_eq!(
        matcher.points(&Opening {
            workplace: Some(Workplace::Onsite),
            ..bare
        }),
        points
    );
    assert_eq!(
        matcher.points(&Opening {
            asks: "We are a team of nine.",
            ..bare
        }),
        points
    );
    let without_place = ResumeFacts {
        place: None,
        country: None,
        ..software()
    };
    let countries = texts(&["DE"]);
    assert_eq!(
        Matcher::new(&without_place).points(&Opening {
            countries: &countries,
            ..bare
        }),
        points
    );
    assert_eq!(value(&ResumeFacts::default(), "Senior Backend Engineer"), 2);
}

#[test]
fn a_step_up_is_worth_less_and_many_steps_little() {
    let junior = facts(&["Junior Accountant"], 1, &["Excel"]);
    let titles = [
        "Junior Accountant",
        "Accountant II",
        "Senior Accountant",
        "Head of Accounting",
    ];
    assert_eq!(titles.map(|title| value(&junior, title)), [5, 4, 3, 1]);
    let asks = |asks| {
        fit(
            &junior,
            &Opening {
                title: "Accountant",
                asks,
                ..Opening::default()
            },
        )
    };
    assert_eq!(asks("At least 1 year of experience in accounting.").value, 5);
    let far = asks("At least 7 years of experience in accounting.");
    assert_eq!(
        (far.value, far.reason.as_str()),
        (2, "The same work as in your resume, but for someone with more years.")
    );
}

/// Years make neither more nor less of a nurse, a cook or a driver.
#[test]
fn where_years_do_not_count_the_title_is_enough() {
    let new = facts(&["Registered Nurse"], 1, &[]);
    let old = facts(&["Registered Nurse"], 25, &[]);
    // Many a hospital and many a shop files all that it offers as internships.
    for level in [Some(Level::Internship), Some(Level::Entry), Some(Level::Senior), None] {
        let job = Opening {
            title: "Registered Nurse",
            level,
            ..Opening::default()
        };
        assert_eq!((fit(&new, &job).value, fit(&old, &job).value), (5, 5), "{level:?}");
    }
    let director = fit(
        &old,
        &Opening {
            title: "Director of Nursing",
            ..Opening::default()
        },
    );
    assert_eq!(
        (director.value, director.reason.as_str()),
        (2, "Close to your work, but with a team to lead.")
    );
}

#[test]
fn work_they_left_counts_less_than_the_work_they_do() {
    let changed = facts(&["Web Developer", "High School Teacher"], 9, &["JavaScript", "React"]);
    let now = fit(
        &changed,
        &Opening {
            title: "Web Developer",
            ..Opening::default()
        },
    );
    let before = fit(
        &changed,
        &Opening {
            title: "High School Teacher",
            ..Opening::default()
        },
    );
    assert!(now.value > before.value, "{now:?} {before:?}");
    assert_eq!(before.reason, "Work you did before.");
}

#[test]
fn a_title_with_a_tool_is_for_who_knows_it() {
    let java = facts(&["Software Developer"], 3, &["Java", "Spring Boot"]);
    let titles = ["Java Developer", "Software Developer", "Ruby Developer"];
    let points = titles.map(|title| {
        Matcher::new(&java).points(&Opening {
            title,
            ..Opening::default()
        })
    });
    assert!(points[0] >= points[1] && points[1] > points[2], "{points:?}");
}

/// A trade that is in none of the lists is still the same trade.
#[test]
fn a_title_no_list_knows_is_compared_by_its_words() {
    let falconer = facts(&["Falconer"], 6, &[]);
    assert_eq!(value(&falconer, "Senior Falconer"), 5);
    assert_eq!(value(&falconer, "Royal Falconer"), 3);
    assert_eq!(value(&falconer, "Thatcher"), 2);
    assert_eq!(value(&falconer, "Accountant"), 2);
}

#[test]
fn a_reason_is_one_sentence_of_what_counted() {
    let (new, abroad) = (texts(&["Ruby", "Elixir", "Azure", "Terraform"]), texts(&["DE"]));
    let known = texts(&["Go", "Python", "AWS", "Kafka"]);
    let none = texts(&[]);
    let reason = |title, skills, countries| {
        let job = Opening {
            title,
            asks: "",
            level: None,
            ..backend_job(skills, &none, countries)
        };
        fit(&software(), &job).reason
    };
    let expected = [
        (
            "Senior Backend Engineer",
            &none,
            &none,
            "The same work and level as in your resume.",
        ),
        ("Backend Engineer", &none, &none, "The same work as in your resume."),
        (
            "Senior Backend Engineer",
            &known,
            &none,
            "The same work and level as in your resume, and you have most of the skills it names.",
        ),
        (
            "Junior Backend Engineer",
            &new,
            &abroad,
            "The same work as in your resume, but for someone with fewer years, with skills your resume does not show and \
             in another country.",
        ),
        (
            "Data Engineer",
            &none,
            &abroad,
            "Close to your work, but in another country.",
        ),
        (
            "Lead Backend Engineer",
            &none,
            &none,
            "The same work as in your resume, but a step up from where you are.",
        ),
        (
            "Office Manager",
            &known,
            &none,
            "Another kind of work than in your resume.",
        ),
    ];
    for (title, skills, countries, said) in expected {
        assert_eq!(reason(title, skills, countries), said, "{title}");
    }
}

#[test]
fn skills_are_listed_once_in_the_words_of_the_job_the_telling_ones_first() {
    let asked = texts(&[
        "Teamwork",
        "communication",
        "Problem solving",
        "k8s",
        "Go",
        "go",
        "Postgres",
        "Apache Kafka",
        "Python 3",
        "AWS",
        "SQL",
        "Kubernetes",
        "Orchid care",
        "PostgreSQL",
        "Ruby",
        "Elixir",
    ]);
    let job = Opening {
        title: "Backend Engineer",
        skills: &asked,
        ..Opening::default()
    };
    let fit = fit(&software(), &job);
    assert_eq!(
        fit.has,
        [
            "k8s",
            "Go",
            "Postgres",
            "Apache Kafka",
            "Python 3",
            "AWS",
            "SQL",
            "Kubernetes"
        ]
    );
    assert_eq!(fit.lacks, ["Ruby", "Elixir", "Orchid care"]);
}

/// The README works this one out step by step. Change both when a weight changes.
#[test]
fn the_example_of_the_readme() {
    let resume = ResumeFacts {
        text: "Trained new nurses on sepsis screening.".into(),
        ..nurse()
    };
    let skills = texts(&["Triage", "BLS", "IV insertion", "Epic", "Trauma care", "Compassion"]);
    let (places, countries) = (texts(&["Round Rock, TX, United States"]), texts(&["US"]));
    let emergency = Opening {
        title: "Registered Nurse - Emergency Department",
        level: Some(Level::Mid),
        field: Some(Field::Healthcare),
        workplace: Some(Workplace::Onsite),
        places: &places,
        countries: &countries,
        skills: &skills,
        asks: "Two years of experience in emergency care.",
    };
    let manager = Opening {
        title: "ICU Nurse Manager",
        ..emergency
    };
    let matcher = Matcher::new(&resume);
    assert_eq!([emergency, manager].map(|job| matcher.points(&job)), [98, 39]);
    assert_eq!(
        matcher.compare(&emergency),
        JobMatch {
            value: 5,
            reason: "The same work and level as in your resume.".into(),
            has: texts(&["Triage", "IV insertion", "Epic"]),
            lacks: texts(&["BLS", "Trauma care"]),
        }
    );
    let manager = matcher.compare(&manager);
    assert_eq!(
        (manager.value, manager.reason.as_str()),
        (2, "Close to your work, but with a team to lead.")
    );
}

/// Many jobs come without a list of skills, and say them in their sentences.
#[test]
fn skills_are_read_from_what_a_job_asks_for_when_it_lists_none() {
    let asks = "You know Golang and Terraform, and you go the extra mile.";
    let fit = fit(
        &software(),
        &Opening {
            title: "Backend Engineer",
            asks,
            ..Opening::default()
        },
    );
    assert_eq!((fit.has, fit.lacks), (texts(&["Go"]), texts(&["Terraform"])));
}

/// "We offer childcare" asks nobody to look after children.
#[test]
fn a_craft_that_running_text_names_is_not_said_to_be_missing() {
    let asks = "We offer childcare and insurance. Our recruitment is quick. You know Python and Terraform.";
    let job = Opening {
        title: "Backend Engineer",
        asks,
        ..Opening::default()
    };
    let fit = fit(&software(), &job);
    assert_eq!((fit.has, fit.lacks), (texts(&["Python"]), texts(&["Terraform"])));
}

#[test]
fn a_language_in_a_title_is_said_to_be_missing() {
    let job = Opening {
        title: "Registered Nurse, Bilingual Spanish",
        ..Opening::default()
    };
    let fit = fit(&nurse(), &job);
    assert_eq!(fit.lacks, texts(&["Spanish"]));
    assert_eq!(
        fit.reason,
        "The same work and level as in your resume, but with skills your resume does not show."
    );
}

/// Between two jobs that fit as well, the one at home comes before one that can be done from home for another place.
#[test]
fn what_is_near_comes_first() {
    let resume = nurse();
    let points = |workplace, place: &str| {
        let job = Opening {
            title: "Registered Nurse",
            workplace: Some(workplace),
            places: &texts(&[place]),
            countries: &texts(&["US"]),
            ..Opening::default()
        };
        Matcher::new(&resume).points(&job)
    };
    let here = points(Workplace::Onsite, "Austin, TX");
    let region = points(Workplace::Onsite, "Dallas, TX");
    let remote = points(Workplace::Remote, "Remote");
    let elsewhere = points(Workplace::Remote, "Sacramento, CA");
    assert!(here > region && region > remote && remote > elsewhere);
}
