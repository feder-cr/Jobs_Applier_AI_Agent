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

/// "Go", "R" and "Chef" are tools, and words that any job can have in its text.
#[test]
fn everyday_words_are_tools_when_a_job_asks_for_them() {
    for (title, skills, asks, has) in [
        ("Backend Engineer", ["Go", "Python"], "You know Go and Python.", "Go"),
        (
            "Java Developer",
            ["Java", "Spring"],
            "You know Java, Spring and Kafka.",
            "Spring",
        ),
        ("Economist", ["R", "Stata"], "You use R and Stata.", "R"),
        (
            "Accountant",
            ["Oracle", "SAP"],
            "Closing the month in Oracle or SAP.",
            "Oracle",
        ),
    ] {
        let job = Opening {
            title,
            asks,
            ..Opening::default()
        };
        let found = fit(&facts(&[title], 5, &skills), &job);
        assert!(found.has.contains(&has.to_owned()), "{title}: {found:?}");
    }
    for (title, asks) in [
        ("Line Cook", "You work with our Chef and love to cook."),
        (
            "Marketing Manager",
            "Go above and beyond at a Series C company. Our Chef cooks for you.",
        ),
    ] {
        let job = Opening {
            title,
            asks,
            ..Opening::default()
        };
        assert_eq!(fit(&long_in(title), &job).lacks, texts(&[]), "{title}");
    }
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

/// Someone with six years in the work of this title.
fn long_in(title: &str) -> ResumeFacts {
    facts(&[title], 6, &[])
}

/// Holds jobs to the value they should have for someone with six years in their work.
fn assert_values(people: &[(&str, &[(&str, u8)])]) {
    for (own, jobs) in people {
        let found: Vec<(&str, u8)> = jobs
            .iter()
            .map(|(title, _)| (*title, value(&long_in(own), title)))
            .collect();
        assert_eq!(found, *jobs, "for a {own}");
    }
}

/// Work that has to do with theirs is a 3 when they could do it next month, and a 2 when they could not.
#[test]
fn professions_that_nobody_could_swap_tomorrow_are_told_apart() {
    assert_values(&[
        ("Paramedic", &[("Paramedic", 5), ("EMT", 3), ("Lifeguard", 1)]),
        (
            "Deckhand",
            &[("Able Seaman", 5), ("Airline Pilot", 2), ("Drone Operator", 2)],
        ),
        (
            "Radiologist",
            &[("Pediatrician", 2), ("Physician", 2), ("Radiology Technician", 1)],
        ),
        (
            "Flight Instructor",
            &[("Dance Instructor", 2), ("Driving Instructor", 2), ("Pilot", 3)],
        ),
        (
            "Dental Hygienist",
            &[("Registered Dental Hygienist", 4), ("Industrial Hygienist", 1)],
        ),
        (
            "Personal Trainer",
            &[
                ("Fitness Coach", 5),
                ("Agile Coach", 1),
                ("Career Coach", 1),
                ("Swim Coach", 2),
            ],
        ),
        ("Behavior Technician", &[("RBT", 5), ("BCBA", 3)]),
        (
            "Lawyer",
            &[
                ("Attorney", 4),
                ("Developer Advocate", 1),
                ("Patient Advocate", 1),
                ("Judge", 3),
            ],
        ),
        (
            "Social Worker",
            &[
                ("Medical Social Worker", 5),
                ("RN Case Manager", 1),
                ("Case Manager", 3),
            ],
        ),
        ("Singer", &[("Composer", 5), ("Lighting Technician", 2)]),
        ("Geologist", &[("Biologist", 2), ("Biostatistician", 1)]),
        (
            "SAP FI/CO Consultant",
            &[
                ("SAP FICO Consultant", 5),
                ("SAP MM Consultant", 3),
                ("SAP Basis Administrator", 2),
            ],
        ),
        (
            "Mechanic",
            &[
                ("Automotive Technician", 5),
                ("Diesel Mechanic", 3),
                ("Aircraft Mechanic", 3),
            ],
        ),
        ("Roofer", &[("Bricklayer", 2), ("Crane Operator", 2), ("Laborer", 3)]),
        ("Taxi Driver", &[("Bus Driver", 3), ("Train Driver", 2)]),
        (
            "Physical Therapist",
            &[("Occupational Therapist", 2), ("Personal Trainer", 1)],
        ),
        ("Product Manager", &[("Product Owner", 3)]),
        ("Business Analyst", &[("Product Owner", 3)]),
        ("Executive Assistant", &[("Chief of Staff", 3)]),
    ]);
}

/// "Accountant / Office Manager" is the work of today twice, and neither half is older than the other.
#[test]
fn both_halves_of_a_title_are_their_work_now() {
    let austin = texts(&["Austin, TX"]);
    let fits = |own: &str, title: &str| {
        let job = Opening {
            title,
            places: &austin,
            ..Opening::default()
        };
        let fit = fit(&facts(&[own, "Cashier"], 6, &[]), &job);
        (fit.value, fit.reason.starts_with("The same work"))
    };
    for (own, halves) in [
        ("Accountant / Office Manager", ["Accountant", "Office Manager"]),
        (
            "Web Developer / Graphic Designer",
            ["Web Developer", "Graphic Designer"],
        ),
        ("Electrician / Site Supervisor", ["Electrician", "Site Supervisor"]),
        ("Cook / Kitchen Manager", ["Cook", "Kitchen Manager"]),
        ("Data Analyst / Data Scientist", ["Data Analyst", "Data Scientist"]),
    ] {
        assert_eq!(halves.map(|title| fits(own, title)), [(5, true); 2], "{own}");
    }
    // Who is senior in one of them need not be so in the other.
    let reason = |title| {
        let job = Opening {
            title,
            ..Opening::default()
        };
        fit(&facts(&["Senior Accountant / Junior Web Developer"], 6, &[]), &job).reason
    };
    let right = "The same work and level as in your resume.";
    assert_eq!(["Senior Accountant", "Junior Web Developer"].map(reason), [right; 2]);
}

/// "Architect" and "planner" are the names of two professions each. The rest of the resume says which one is theirs.
#[test]
fn a_title_with_two_professions_means_the_one_the_resume_speaks_of() {
    const HOUSES: (&str, Field) = ("Architect", Field::Engineering);
    const SOFTWARE: (&str, Field) = ("Solutions Architect", Field::Software);
    const CITY: (&str, Field) = ("City Planner", Field::Operations);
    const FACTORY: (&str, Field) = ("Production Planner", Field::Operations);
    let text = |text: &str| ResumeFacts {
        text: text.into(),
        ..facts(&["Architect"], 8, &[])
    };
    const DATA: (&str, Field) = ("Data Analyst", Field::Data);
    const ELECTRICITY: (&str, Field) = ("Electrical Engineer", Field::Engineering);
    const PROGRAMS: (&str, Field) = ("Software Engineer", Field::Software);
    for (resume, [(own, own_field), (other, other_field)]) in [
        (
            facts(&["Architect"], 8, &["Revit", "AutoCAD", "Building codes"]),
            [HOUSES, SOFTWARE],
        ),
        (facts(&["Architect", "Drafter"], 8, &[]), [HOUSES, SOFTWARE]),
        (
            text("Drew schools in AutoCAD.\nKept the Revit standards of an office of 18."),
            [HOUSES, SOFTWARE],
        ),
        (
            facts(&["Architect"], 8, &["Java", "Kubernetes", "AWS"]),
            [SOFTWARE, HOUSES],
        ),
        (facts(&["Architect", "Software Engineer"], 8, &[]), [SOFTWARE, HOUSES]),
        (
            facts(&["Senior Planner", "Associate Planner"], 8, &["Zoning"]),
            [CITY, FACTORY],
        ),
        (facts(&["Planner"], 8, &["Inventory", "Supply chain"]), [FACTORY, CITY]),
        (
            facts(&["Engineer"], 8, &["Python", "AWS", "Kubernetes"]),
            [PROGRAMS, ELECTRICITY],
        ),
        (facts(&["Analyst"], 8, &["Tableau", "SQL"]), [DATA, HOUSES]),
    ] {
        let judged = |title, field| {
            let job = Opening {
                title,
                field: Some(field),
                ..Opening::default()
            };
            fit(&resume, &job)
        };
        let (own, other) = (judged(own, own_field), judged(other, other_field));
        assert!(own.value >= 4, "{:?} {:?}: {own:?}", resume.titles, resume.skills);
        assert_eq!(other.value, 1, "{:?} {:?}: {other:?}", resume.titles, resume.skills);
        assert_eq!(other.reason, "Another kind of work than in your resume.");
    }
    // Nothing says which, so it can be either and is never sure. To manage projects goes with all of them.
    for (title, jobs) in [
        ("Architect", [HOUSES, SOFTWARE]),
        ("Planner", [CITY, FACTORY]),
        ("Engineer", [PROGRAMS, ELECTRICITY]),
    ] {
        for (job, field) in jobs {
            let austin = texts(&["Austin, TX"]);
            let job = Opening {
                title: job,
                field: Some(field),
                places: &austin,
                ..Opening::default()
            };
            assert_eq!(
                fit(&facts(&[title], 8, &["Project management"]), &job).value,
                4,
                "{title}: {job:?}"
            );
        }
    }
    // The full name says it by itself.
    for title in ["Capacity Planner", "Manufacturing Planner"] {
        assert_eq!(value(&facts(&[title], 8, &[]), "City Planner"), 1, "{title}");
    }
}

/// Two "engineers" need not do the same. Two "conformity engineers" do, whichever kind of engineer that is.
#[test]
fn the_same_words_that_say_more_than_a_name_are_the_same_work() {
    let austin = texts(&["Austin, TX"]);
    let judged = |own: &str, skills: &[&str], title: &str, field| {
        let job = Opening {
            title,
            field,
            places: &austin,
            ..Opening::default()
        };
        fit(&facts(&[own], 6, skills), &job)
    };
    for (title, skills, field) in [
        (
            "Conformity Engineer",
            &["Python", "AWS", "Kubernetes"][..],
            Some(Field::Engineering),
        ),
        ("Conformity Engineer", &[], Some(Field::Engineering)),
        ("Conformity Engineer", &[], None),
        ("Heritage Architect", &["AWS"], Some(Field::Engineering)),
    ] {
        let fit = judged(title, skills, title, field);
        assert!(
            fit.value == 5 && fit.reason.starts_with("The same work"),
            "{title}: {fit:?}"
        );
    }
    let programs = &["Python", "AWS", "Kubernetes"];
    assert_eq!(
        judged("Engineer", programs, "Engineer", Some(Field::Engineering)).value,
        1
    );
}

/// "HR and Marketing" is two works, and not one with two meanings.
#[test]
fn two_works_in_one_title_are_both_theirs() {
    let resume = facts(&["HR and Marketing"], 6, &["Google Ads", "SEO"]);
    for title in ["HR Generalist", "Marketing Specialist"] {
        assert!(value(&resume, title) >= 4, "{title}");
    }
}

/// A "researcher" can be one in law, in shares or in biology.
#[test]
fn research_is_the_same_work_only_in_the_same_subject() {
    let skills = ["CRISPR", "qPCR", "Cell culture"];
    let biologist = facts(
        &["Senior Scientist, Molecular Biology", "Postdoctoral Research Associate"],
        7,
        &skills,
    );
    let shared = texts(&["CRISPR", "qPCR"]);
    let other = texts(&["Westlaw"]);
    let judged = |title, skills| {
        let job = Opening {
            title,
            skills,
            ..Opening::default()
        };
        fit(&biologist, &job)
    };
    for title in [
        "Senior Legal Researcher",
        "Equity Research Associate",
        "Research Scientist, Machine Learning",
        "Research Scientist",
    ] {
        let fit = judged(title, &other);
        assert!(fit.value <= 3, "{title}: {fit:?}");
        assert!(
            fit.reason.starts_with("Close to your work, but")
                && fit.reason.contains("in a subject that may not be yours"),
            "{title}: {fit:?}"
        );
    }
    for (title, skills) in [
        ("Senior Scientist, Molecular Biology", &other),
        ("Scientist, Cell Biology", &[][..].to_vec()),
        ("Research Scientist", &shared),
    ] {
        let fit = judged(title, skills);
        assert!(
            fit.value >= 4 && fit.reason.starts_with("The same work"),
            "{title}: {fit:?}"
        );
    }
    // The name of this one says its subject.
    let physicist = fit(
        &facts(&["Physicist"], 6, &[]),
        &Opening {
            title: "Physicist",
            ..Opening::default()
        },
    );
    assert!(physicist.reason.starts_with("The same work"), "{physicist:?}");
}

#[test]
fn a_service_technician_is_one_of_a_trade() {
    assert_values(&[
        (
            "HVAC Service Technician",
            &[
                ("HVAC Technician", 5),
                ("HVAC Installation Technician", 4),
                ("Field Service Technician", 3),
                ("Automotive Service Technician", 2),
                ("IT Service Technician", 1),
                // However it is written.
                ("Service Technician - HVAC", 5),
                ("HVAC/R Service Technician", 5),
                ("HVAC Service and Installation Technician", 5),
                ("Commercial Service Technician", 3),
            ],
        ),
        (
            "Service Technician",
            &[("Service Technician", 5), ("HVAC Service Technician", 3)],
        ),
        (
            "Electrical Site Engineer",
            &[("Electrical Engineer", 4), ("Civil Engineer", 2)],
        ),
    ]);
}

#[test]
fn who_leads_others_is_told_from_who_does_not() {
    for (own, title) in [
        ("Security Guard", "Security Supervisor"),
        ("Security Guard", "Security Manager"),
        ("Housekeeper", "Housekeeping Manager"),
        ("Cook", "Kitchen Manager"),
        ("Cook", "Executive Chef"),
        ("Farm Worker", "Farm Manager"),
        ("Electrician", "Electrical Foreman"),
        ("Electrician", "Electrician Foreman"),
        ("Carpenter", "Carpentry Foreman"),
        ("Roofer", "Roofing Foreman"),
        ("Pharmacist", "Pharmacy Manager"),
        ("Painter", "Painting Foreman"),
        ("Drywall Installer", "Drywall Foreman"),
        ("Mason", "Concrete Foreman"),
        ("Mechanic", "Shop Foreman"),
    ] {
        let job = Opening {
            title,
            ..Opening::default()
        };
        let fit = fit(&long_in(own), &job);
        let said = "The same work as in your resume, but with a team to lead.";
        assert_eq!((fit.value, fit.reason.as_str()), (3, said), "{title} for a {own}");
        assert_eq!(value(&long_in(title), title), 5, "{title} for the same");
    }
    let intern = facts(&["Pharmacy Intern"], 1, &[]);
    assert_eq!(
        ["Pharmacist", "Pharmacy Manager"].map(|title| value(&intern, title)),
        [4, 2]
    );
    // The best of a kitchen or a crew is a step up, and has no team of their own.
    assert_values(&[
        ("Cook", &[("Sous Chef", 4), ("Chef de Partie", 5)]),
        ("Registered Nurse", &[("Charge Nurse", 4)]),
        ("Charge Nurse", &[("Registered Nurse", 5), ("Charge Nurse", 5)]),
        (
            "Electrician",
            &[
                ("Lead Electrician", 4),
                ("Journeyman Electrician", 5),
                ("Apprentice Electrician", 2),
            ],
        ),
    ]);
}

/// "Chef" and "Spring" are tools as well, and "labor" is a part of "laboratory" in German.
#[test]
fn everyday_words_in_a_title_are_what_they_say() {
    let intern = facts(&["Junior Software Engineer"], 0, &["Python"]);
    for (resume, title) in [
        (&long_in("Line Cook"), "Sous Chef"),
        (&long_in("Truck Driver"), "Class C Driver"),
        (&long_in("Medical Receptionist"), "Patient Access Representative"),
        (&intern, "Software Engineer Intern (Spring 2027)"),
        (&intern, "Software Engineer Intern - Spring"),
        (&intern, "Software Engineer Co-op, Winter/Spring"),
    ] {
        let job = Opening {
            title,
            field: resume.titles[0].contains("Software").then_some(Field::Software),
            ..Opening::default()
        };
        let fit = fit(resume, &job);
        assert!(fit.value >= 4 && fit.lacks.is_empty(), "{title}: {fit:?}");
    }
    assert_values(&[
        (
            "General Labor",
            &[("General Labor", 5), ("Warehouse Associate", 4), ("Lab Technician", 1)],
        ),
        ("Waiter", &[("Server", 5), ("Server Technician", 1)]),
        ("Construction Manager", &[("School Superintendent", 1)]),
        ("Security Guard", &[("Unarmed Guard", 5)]),
        (
            "Construction Worker",
            &[("Construction Labor", 5), ("Commercial Foreman", 3)],
        ),
        (
            "Sales Representative",
            &[
                ("Commercial Foreman", 1),
                ("Commercial", 4),
                ("Front End Supervisor", 1),
            ],
        ),
        (
            "Laboratory Technician",
            &[("General Labor", 1), ("Mitarbeiter (m/w/d) Labor", 5)],
        ),
        (
            "Cuisinier",
            &[
                ("Chef de partie", 5),
                ("Chef de service éducatif H/F", 1),
                ("Chef(fe) de projet H/F", 1),
            ],
        ),
        (
            "Technical Support Specialist",
            &[("Part-Time Manager", 1), ("Technicien(ne) support H/F", 4)],
        ),
    ]);
}

#[test]
fn an_analyst_is_told_by_what_they_analyse() {
    let skills = ["SQL", "Tableau", "Excel"];
    let analyst = facts(&["Data Analyst"], 4, &skills);
    let known = texts(&skills);
    let titles = [
        "Data Analyst",
        "Marketing Analyst",
        "Sales Analyst",
        "Operations Analyst",
        "HR Analyst",
    ];
    let values = titles.map(|title| {
        let job = Opening {
            title,
            skills: &known,
            ..Opening::default()
        };
        let fit = fit(&analyst, &job);
        (fit.value, fit.reason.starts_with("Close to your work"))
    });
    assert_eq!(values, [(5, false), (4, true), (4, true), (4, true), (4, true)]);
    assert_values(&[
        (
            "Marketing Analyst",
            &[("Marketing Analyst", 4), ("Social Media Manager", 2)],
        ),
        ("Operations Coordinator", &[("Operations Analyst", 3)]),
    ]);
}

#[test]
fn nobody_is_told_to_lack_their_own_trade() {
    for (own, skills, asked) in [
        (
            "Backend Engineer",
            &["Java", "Spring Boot", "PostgreSQL"][..],
            &[
                "backend development",
                "Spring",
                "databases",
                "object-oriented programming",
            ][..],
        ),
        (
            "Full Stack Developer",
            &[],
            &["frontend development", "backend development", "web development"],
        ),
        (
            "Physical Therapist Assistant",
            &[],
            &["physical therapy", "patient care"],
        ),
        ("Occupational Therapist", &[], &["occupational therapy"]),
        ("Speech Language Pathologist", &[], &["speech therapy"]),
        ("Pharmacist", &[], &["dispensing medications"]),
        ("Electrician", &[], &["electrical work"]),
        ("Truck Driver", &[], &["truck driving"]),
        ("Baker", &[], &["baking"]),
        ("Landscaper", &[], &["landscaping"]),
        ("Mechanic", &[], &["automotive repair"]),
        ("Mason", &[], &["masonry"]),
        ("Civil Engineer", &[], &["civil engineering"]),
        ("Data Scientist", &[], &["data science"]),
        ("Counselor", &[], &["counseling"]),
        ("Account Manager", &[], &["account management"]),
        ("Janitor", &[], &["cleaning"]),
    ] {
        let asked = texts(asked);
        let job = Opening {
            title: own,
            skills: &asked,
            ..Opening::default()
        };
        assert_eq!(fit(&facts(&[own], 5, skills), &job).lacks, texts(&[]), "{own}");
    }
}

#[test]
fn work_that_was_only_close_is_not_said_to_have_been_theirs() {
    let job = |title| Opening {
        title,
        ..Opening::default()
    };
    let once_barista = facts(&["Accountant", "Barista"], 8, &[]);
    assert_eq!(fit(&once_barista, &job("Barista")).reason, "Work you did before.");
    assert_eq!(
        fit(&once_barista, &job("Waiter")).reason,
        "Close to work you did before."
    );
    // Who did the work is no intern in it, however long ago that was.
    let once_accountant = facts(&["Teacher", "Senior Accountant"], 12, &[]);
    let values = ["Senior Accountant", "Accounting Intern"].map(|title| value(&once_accountant, title));
    assert_eq!(values, [3, 2]);
}

/// "Three to five years" are for someone with three as well as for someone with five.
#[test]
fn a_range_of_years_is_right_for_all_within_it() {
    let with = |years, asks| {
        let job = Opening {
            title: "Accountant",
            asks,
            ..Opening::default()
        };
        fit(&facts(&["Accountant"], years, &[]), &job).reason
    };
    let right = "The same work and level as in your resume.";
    for asks in [
        "3-5 years of experience.",
        "3 to 5 years of experience.",
        "Between 3 and 5 years of experience.",
    ] {
        assert_eq!([3, 5].map(|years| with(years, asks)), [right, right], "{asks}");
    }
}

/// What a "kitchen clerk" does is a guess, but another one does the same.
#[test]
fn the_same_words_are_the_same_work() {
    assert_values(&[(
        "Kitchen Clerk",
        &[("Kitchen Clerk", 5), ("Clerk, Kitchen", 5), ("Kitchen Agent", 4)],
    )]);
}
