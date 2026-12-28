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
        ("General Labor", "General Labor"),
        ("HVAC Service Technician", "HVAC Service Technician"),
        ("Chief of Staff", "Chief of Staff"),
        ("Charge Nurse", "Charge Nurse"),
    ] {
        assert_eq!(looked_for(&[title]), [searched], "{title}");
    }
}

/// What stands behind the name of the work is for the reader, and the name of an employer is never searched for.
#[test]
fn a_search_ends_where_a_title_stops_to_say_what_the_work_is() {
    for (title, searched) in [
        ("Registered Nurse at Mercy Lakes Hospital", "Registered Nurse"),
        ("registered nurse at mercy lakes hospital", "registered nurse"),
        ("Projektleiter bei Ostermeier Bau GmbH", "Projektleiter"),
        ("Infirmière chez Clinique des Tilleuls", "Infirmière"),
        ("Enfermera en Hospital San Telmo", "Enfermera"),
        ("Software Engineer at Northwind | Rust", "Software Engineer"),
        ("Engineer at Northwind", "Engineer"),
        ("Assistant at Northwind Foods", "Assistant"),
        ("Software Engineer for Northwind", "Software Engineer"),
        ("Registered Nurse returning to work", "Registered Nurse"),
        ("Electrician with ten years of experience", "Electrician"),
        ("Koch mit Erfahrung", "Koch"),
        ("Executive Assistant to the CEO", "Executive Assistant"),
        ("Registered Nurse Full Time", "Registered Nurse"),
        // These words belong to the work.
        ("Head of Marketing at Northwind", "Head of Marketing"),
        ("Director of Nursing", "Director of Nursing"),
        ("Chef de projet chez Northwind", "Chef de projet"),
        ("Mechanic at sea", "Mechanic at sea"),
        ("Assistant to the CEO", "Assistant to the CEO"),
        ("Fachkraft für Lagerlogistik", "Fachkraft für Lagerlogistik"),
        ("Técnico en Electricidad", "Técnico en Electricidad"),
        ("Lecturer in Economics", "Lecturer in Economics"),
        (
            "Project Manager in Renewable Energy",
            "Project Manager in Renewable Energy",
        ),
        ("Projektleiter im Hochbau", "Projektleiter im Hochbau"),
        ("Buyer in Fashion", "Buyer in Fashion"),
        (
            "Sales Representative for Medical Devices",
            "Sales Representative for Medical Devices",
        ),
        // A slash with no other work behind it, or none before it.
        ("Software Engineer / Contract", "Software Engineer"),
        ("Driver / Warehouse", "Driver"),
        ("Owner / Head Baker", "Baker"),
        ("Senior / Lead Engineer", "Engineer"),
        ("UI/UX Designer", "UI/UX Designer"),
        ("CNC Operator / Programmer", "CNC Operator"),
        ("Software/Web Developer", "Software/Web Developer"),
        ("Developer / Java", "Developer / Java"),
        ("Pizza Cook/Line Cook", "Pizza Cook"),
    ] {
        assert_eq!(looked_for(&[title]), [searched], "{title}");
    }
}

/// "Clerk" alone finds all clerks, and "Accounts Payable" no title.
#[test]
fn a_name_in_several_parts_is_put_together() {
    for (title, searched) in [
        ("Engineer, Software", "Software Engineer"),
        ("Clerk, Accounts Payable", "Accounts Payable Clerk"),
        ("Ingénieur, génie civil", "Ingénieur génie civil"),
        // One of the parts is a title of its own.
        ("Consultant | Business Analyst", "Business Analyst"),
        // Nobody else calls it by all these words.
        ("Analyst, Student Investment Fund", "Investment Analyst"),
        // Who assists the manager is no sales assistant.
        ("Assistant Manager - Sales", "Sales Manager"),
        ("Associate Director, Sales", "Sales Director"),
    ] {
        assert_eq!(looked_for(&[title]), [searched], "{title}");
    }
}

/// "Scientist" finds all sciences, so their own goes with it.
#[test]
fn a_researcher_is_looked_for_with_the_subject() {
    for (title, searched) in [
        ("Senior Scientist, Molecular Biology", "Molecular Biology Scientist"),
        ("Research Associate - Immunology", "Immunology Research Associate"),
        ("Researcher of Ancient History", "Researcher of Ancient History"),
        ("Legal Researcher", "Legal Researcher"),
        ("Chercheur, biologie moléculaire", "Chercheur biologie moléculaire"),
        // A city and a company are no subject.
        ("Scientist, Boston", "Scientist"),
        ("Scientist, Northwind Labs", "Scientist"),
    ] {
        assert_eq!(looked_for(&[title]), [searched], "{title}");
    }
}

#[test]
fn each_half_of_a_title_with_two_works_is_a_search() {
    for (title, searched) in [
        ("Accountant / Office Manager", vec!["Accountant", "Office Manager"]),
        (
            "Forklift Operator / Warehouse Associate",
            vec!["Forklift Operator", "Warehouse Associate"],
        ),
        ("Barista / Cashier", vec!["Barista", "Cashier"]),
        // This one finds no more than the first.
        ("Barista / Shift Supervisor", vec!["Barista"]),
        ("Waiter / Waitress", vec!["Waiter"]),
        ("Développeuse / Développeur - Stage", vec!["Développeuse"]),
    ] {
        assert_eq!(looked_for(&[title]), searched, "{title}");
    }
}

/// A "planner" can plan cities or production, and a search for the word alone finds both.
#[test]
fn a_title_with_several_meanings_is_looked_for_as_the_one_it_has() {
    let looked_for = |title: &str, skills: &[&str], text: &str| {
        titles_to_look_for(&ResumeFacts {
            titles: vec![title.into()],
            skills: skills.iter().map(|&skill| skill.into()).collect(),
            text: text.into(),
            ..ResumeFacts::default()
        })
    };
    assert_eq!(looked_for("Senior Planner", &["Zoning"], ""), ["Urban Planner"]);
    assert_eq!(looked_for("Senior Planner", &[], ""), ["Planner"]);
    assert_eq!(looked_for("Architect", &["Revit", "AutoCAD"], ""), ["Architect"]);
    // The full name is English, and their jobs are not.
    let german = "Ich plane Straßen und Plätze für die Stadt und mit den Menschen in der Stadt";
    assert_eq!(looked_for("Planner", &["Zoning"], german), ["Planner"]);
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
    // The plainer of the two finds the other as well.
    assert_eq!(
        looked_for(&["Photographer & Retoucher", "Freelance Photographer"]),
        ["Photographer"]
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
