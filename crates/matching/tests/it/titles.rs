//! The titles worth looking for.

use contract::ResumeFacts;
use matching::{names_work, titles_to_look_for};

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
