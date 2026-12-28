//! What a title says: which are worth looking for, and which are the same work.

use contract::{Field, ResumeFacts};
use matching::{Matcher, Opening, names_work, titles_to_look_for};

fn looked_for(titles: &[&str]) -> Vec<String> {
    titles_to_look_for(&ResumeFacts {
        titles: titles.iter().map(|&title| title.into()).collect(),
        ..ResumeFacts::default()
    })
}

#[test]
fn a_search_has_no_words_for_a_level_and_none_that_say_nothing_of_the_work() {
    for (title, searched) in [
        ("Senior Backend Engineer", "Backend Engineer"),
        ("Sr. Accountant", "Accountant"),
        ("Data Engineer II", "Data Engineer"),
        ("Werkstudent Softwareentwicklung (m/w/d)", "Softwareentwicklung"),
        ("Registered Nurse, Emergency", "Registered Nurse"),
        ("Software Engineer - Payments", "Software Engineer"),
        ("Barista / Cashier", "Barista"),
        ("Full Time Night Shift Security Guard", "Security Guard"),
        ("3rd Grade Teacher", "Teacher"),
        ("Conseillère commerciale H/F", "Conseillère commerciale"),
        ("Auxiliar administrativa", "Auxiliar administrativa"),
        // Without these words the search would be for other work, or for none.
        ("Head of Marketing", "Head of Marketing"),
        ("Assistant Store Manager", "Assistant Store Manager"),
        ("Product Manager", "Product Manager"),
        ("Line Supervisor", "Line Supervisor"),
        ("Senior Falconer", "Falconer"),
        // Two titles side by side have no third between them.
        ("Sales Executive / Assistant Manager", "Sales Executive"),
        ("General Labor", "General Labor"),
        ("HVAC Service Technician", "HVAC Service Technician"),
        ("Chief of Staff", "Chief of Staff"),
        ("Charge Nurse", "Charge Nurse"),
    ] {
        assert_eq!(looked_for(&[title]), [searched], "{title}");
    }
}

#[test]
fn no_two_searches_find_the_same() {
    assert_eq!(
        looked_for(&["Senior Software Engineer", "Software Developer", "Programmer"]),
        ["Software Engineer"]
    );
    assert_eq!(
        looked_for(&["Registered Nurse", "RN - ICU", "Staff Nurse"]),
        ["Registered Nurse"]
    );
    assert_eq!(
        looked_for(&["Backend Engineer", "Junior Backend Developer"]),
        ["Backend Engineer"]
    );
}

#[test]
fn there_are_three_at_most_and_work_of_long_ago_is_left_out() {
    let titles = [
        "Data Scientist",
        "Data Analyst",
        "Data Engineer",
        "Machine Learning Engineer",
        "Waiter",
    ];
    let found = looked_for(&titles);
    assert!((1..=3).contains(&found.len()), "{found:?}");
    assert_eq!(found[0], "Data Scientist");
    assert_eq!(looked_for(&["Accountant", "Waiter"]), ["Accountant"]);
    // Who went back to it more than once may do so again.
    assert_eq!(
        looked_for(&["Accountant", "Waiter", "Waitress"]),
        ["Accountant", "Waiter"]
    );
    assert!(looked_for(&[]).is_empty());
}

/// For the reader of resumes, which has to tell a title from a company.
#[test]
fn a_line_names_work_only_where_that_is_sure() {
    for title in [
        "Dental Hygienist",
        "Senior Scrum Master",
        "Fachkraft für Lagerlogistik",
        "Infirmière de nuit",
        "Realtor",
    ] {
        assert!(names_work(title), "{title}");
    }
    // The last one can sell, or do accounts.
    for line in [
        "Bright Smile Dental",
        "Fernhill Partners",
        "Bäckerei Schulz",
        "Dallas, TX",
        "Account Executive",
        "",
    ] {
        assert!(!names_work(line), "{line}");
    }
}

/// The value of a job for someone who had one title, and of whom nothing else is known.
fn value(title: &str, job: &str, field: Option<Field>) -> u8 {
    let resume = ResumeFacts {
        titles: vec![title.into()],
        ..ResumeFacts::default()
    };
    let job = Opening {
        title: job,
        field,
        ..Opening::default()
    };
    Matcher::new(&resume).compare(&job).value
}

/// Titles as they stand in ads and on profiles, with the plain name of their work and the field they are filed under.
#[test]
fn a_usual_title_is_the_work_it_says() {
    let works: [(&str, Field, &[&str]); 31] = [
        (
            "Software Engineer",
            Field::Software,
            &[
                "Software Development Engineer",
                "Software Development Engineer II",
                "Application Developer",
                "Applications Developer",
                "Desktop Application Developer",
                "Application Development Engineer",
                "Software Design Engineer",
                "Software Applications Engineer",
                "Software Product Engineer",
                "Software Systems Engineer",
                "Software R&D Engineer",
                "Software Engineer - Applications",
                "Product Engineer",
                "Technology Analyst",
                "IT Developer",
            ],
        ),
        ("Backend Engineer", Field::Software, &["Server Side Engineer"]),
        ("Frontend Engineer", Field::Software, &["Frontend Web Developer"]),
        ("Full Stack Engineer", Field::Software, &["Full Stack Web Developer"]),
        ("Web Developer", Field::Software, &["Web Application Developer"]),
        (
            "Mobile Engineer",
            Field::Software,
            &["Mobile Application Developer", "Mobile App Developer"],
        ),
        (
            "DevOps Engineer",
            Field::Software,
            &["Cloud Operations Engineer", "Systems Reliability Engineer"],
        ),
        (
            "QA Engineer",
            Field::Software,
            &[
                "QA Automation Engineer",
                "Quality Automation Engineer",
                "Software Quality Engineer",
                "Software Automation Engineer",
                "Software Development Engineer in Test",
                "Software Engineer in Test",
                "Software Testing Engineer",
                "Quality Engineer",
                "Automation Engineer",
                "SDET",
            ],
        ),
        (
            "Machine Learning Engineer",
            Field::Data,
            &["AI Software Engineer", "Prompt Engineer", "AI Specialist"],
        ),
        (
            "Data Engineer",
            Field::Data,
            &[
                "Data Platform Engineer",
                "Software Engineer, Data",
                "Data Integration Engineer",
                "Data Modeler",
            ],
        ),
        ("Data Analyst", Field::Data, &["Reporting Specialist", "Datenanalystin"]),
        (
            "Graphic Designer",
            Field::Design,
            &["Marketing Designer", "Artworker", "Graphic and Web Designer"],
        ),
        (
            "Network Engineer",
            Field::It,
            &[
                "Network Operations Engineer",
                "Network Support Engineer",
                "Architecte réseau et sécurité",
            ],
        ),
        (
            "Systems Administrator",
            Field::It,
            &["System Admin", "Infrastructure Analyst"],
        ),
        (
            "Security Engineer",
            Field::It,
            &[
                "Security Operations Analyst",
                "Cyber Defense Analyst",
                "Security Specialist",
            ],
        ),
        ("Database Administrator", Field::It, &["Database Analyst"]),
        (
            "IT Support Specialist",
            Field::It,
            &["1st Level Support", "IT Operations Specialist", "IT Engineer"],
        ),
        (
            "Sales Representative",
            Field::Sales,
            &[
                "SDR",
                "BDR",
                "Business Development Representative",
                "Business Development Executive",
            ],
        ),
        (
            "Sales Manager",
            Field::Sales,
            &["Director of Sales", "Inside Sales Manager"],
        ),
        ("Accountant", Field::Finance, &["R2R Analyst", "Accounts Executive"]),
        (
            "Financial Analyst",
            Field::Finance,
            &["Commercial Analyst", "Financial Reporting Analyst"],
        ),
        (
            "Accounts Payable Specialist",
            Field::Finance,
            &["AP Clerk", "Purchase Ledger Clerk", "Invoice Processing Specialist"],
        ),
        (
            "Marketing Specialist",
            Field::Marketing,
            &["Marketing Operations Specialist"],
        ),
        (
            "Digital Marketing Specialist",
            Field::Marketing,
            &[
                "Paid Search Specialist",
                "Digital Marketing Analyst",
                "Affiliate Manager",
            ],
        ),
        (
            "Content Writer",
            Field::Marketing,
            &["Content Marketing Specialist", "Content Editor"],
        ),
        ("HR Generalist", Field::People, &["HR Operations Specialist"]),
        ("Recruiter", Field::People, &["Sourcing Specialist", "Resourcer"]),
        ("Architect", Field::Engineering, &["Project Architect", "Architektin"]),
        (
            "Urban Planner",
            Field::Engineering,
            &["Planner II", "Community Planner"],
        ),
        (
            "Production Planner",
            Field::Operations,
            &["Planner", "Operations Planner"],
        ),
        ("Psychologe", Field::Healthcare, &["Psychologin"]),
    ];
    for (work, field, titles) in works {
        for title in titles {
            let values = [value(work, title, Some(field)), value(title, work, Some(field))];
            assert!(values.iter().all(|value| *value >= 4), "{work}, {title}: {values:?}");
        }
    }
}

#[test]
fn the_same_work_has_one_name_for_women_and_men() {
    for (man, woman) in [
        ("Architekt", "Architektin"),
        ("Physiotherapeut", "Physiotherapeutin"),
        ("Fotograf", "Fotografin"),
        ("Assistant social", "Assistante sociale"),
        ("Secrétaire médical", "Secrétaire médicale"),
        ("Directeur général", "Directrice générale"),
        ("Avocat", "Avocate"),
        ("Psicólogo", "Psicóloga"),
        ("Maestro", "Maestra"),
        ("Dependiente", "Dependienta"),
        ("Impiegato amministrativo", "Impiegata amministrativa"),
        ("Direttore commerciale", "Direttrice commerciale"),
        ("Arquiteto", "Arquiteta"),
    ] {
        let values = [value(man, woman, None), value(woman, man, None)];
        assert!(values.iter().all(|value| *value >= 4), "{man}, {woman}: {values:?}");
    }
}

/// Words that two professions share do not make them one.
#[test]
fn a_title_with_words_of_another_work_is_not_that_work() {
    for (one, other, field) in [
        (
            "Software Development Engineer",
            "Mechanical Engineer",
            Field::Engineering,
        ),
        ("Application Developer", "Field Service Engineer", Field::Engineering),
        ("QA Automation Engineer", "PLC Automation Engineer", Field::Engineering),
        (
            "Software Quality Engineer",
            "Supplier Quality Engineer",
            Field::Engineering,
        ),
        ("Mechanical Engineer", "Software Design Engineer", Field::Software),
        ("PLC Programmer", "Automation Engineer", Field::Software),
        ("Community Planner", "Production Planner", Field::Operations),
        ("Production Planner", "City Planner", Field::Engineering),
        ("Architecte", "Architecte réseau et sécurité", Field::It),
        ("Architecte", "Architecte Hardware", Field::Engineering),
        ("Architetto", "Architetto di rete", Field::It),
        ("Solutions Architect", "Architect", Field::Engineering),
        ("Account Manager", "Accountant", Field::Finance),
        ("Accounts Executive", "Sales Representative", Field::Sales),
    ] {
        let value = value(one, other, Some(field));
        assert!(value <= 2, "{one}, {other}: {value}");
    }
}
