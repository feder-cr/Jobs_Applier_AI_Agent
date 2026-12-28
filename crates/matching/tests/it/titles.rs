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
        ("PLC/SCADA Systems Technician", "PLC/SCADA Systems Technician"),
        ("Film Director", "Film Director"),
    ] {
        assert_eq!(looked_for(&[title])[0], searched, "{title}");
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
        assert_eq!(looked_for(&[title])[0], searched, "{title}");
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
        assert_eq!(looked_for(&[title])[0], searched, "{title}");
    }
}

/// Few ads have all the words of a long title. So the name of the work is looked for as well, after the title itself.
#[test]
fn a_long_title_is_looked_for_by_its_plain_name_too() {
    for (title, searched) in [
        ("OTR Truck Driver", &["OTR Truck Driver", "Truck Driver"][..]),
        (
            "HVAC Service Technician",
            &["HVAC Service Technician", "HVAC Technician"],
        ),
        ("Buyer in Fashion", &["Buyer in Fashion", "Buyer"]),
        ("Vendeuse en prêt-à-porter", &["Vendeuse en prêt-à-porter", "Vendeuse"]),
        // That someone may do the work is in few titles of jobs.
        ("Licensed Electrician", &["Electrician"]),
        ("Staatlich anerkannte Erzieherin", &["Erzieherin"]),
        ("Licensed Practical Nurse", &["Licensed Practical Nurse"]),
        ("Certified Nursing Assistant", &["Certified Nursing Assistant"]),
        // The name alone is another work, no title, or all that there is.
        ("Clerk, Accounts Payable", &["Accounts Payable Clerk"]),
        (
            "Research Scientist, Molecular Biology",
            &["Molecular Biology Research Scientist"],
        ),
        ("Registered Nurse", &["Registered Nurse"]),
        ("Backend Engineer", &["Backend Engineer"]),
    ] {
        assert_eq!(looked_for(&[title]), searched, "{title}");
    }
    // Their other work goes before it.
    assert_eq!(
        looked_for(&["OTR Truck Driver", "Forklift Operator", "Warehouse Associate"]).len(),
        3
    );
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
    let works: [(&str, Field, &[&str]); 40] = [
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
            &[
                "Cloud Operations Engineer",
                "Systems Reliability Engineer",
                "Reliability Engineer",
            ],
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
            &[
                "AI Software Engineer",
                "Prompt Engineer",
                "AI Specialist",
                "AI & Automation Engineer",
            ],
        ),
        (
            "Data Engineer",
            Field::Data,
            &[
                "Data Platform Engineer",
                "Software Engineer, Data",
                "Data Integration Engineer",
                "Data Modeler",
                "Data Engineering Lead",
            ],
        ),
        ("Data Analyst", Field::Data, &["Reporting Specialist", "Datenanalystin"]),
        (
            "Graphic Designer",
            Field::Design,
            &[
                "Marketing Designer",
                "Artworker",
                "Graphic and Web Designer",
                "Graphic Design Lead",
            ],
        ),
        ("UX Designer", Field::Design, &["UX Design Lead"]),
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
            &[
                "1st Level Support",
                "IT Operations Specialist",
                "IT Engineer",
                "Technology Analyst",
                "Info Technology Analyst",
            ],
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
        (
            "Key Account Manager",
            Field::Sales,
            &[
                "Key Accounts Manager",
                "National Accounts Manager",
                "Major Accounts Executive",
            ],
        ),
        ("Account Manager", Field::Sales, &["Accounts Manager"]),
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
        ("Marketing Analyst", Field::Marketing, &["Digital Marketing Analyst"]),
        ("Management Consultant", Field::Consulting, &["AI Consultant"]),
        ("HR Generalist", Field::People, &["HR Operations Specialist"]),
        ("Recruiter", Field::People, &["Sourcing Specialist", "Resourcer"]),
        ("Architect", Field::Engineering, &["Project Architect", "Architektin"]),
        (
            "Urban Planner",
            Field::Engineering,
            &["Planner II", "Community Planner"],
        ),
        (
            "Mechanical Engineer",
            Field::Engineering,
            &["Mechanical Engineering Lead"],
        ),
        (
            "Production Planner",
            Field::Operations,
            &["Planner", "Operations Planner"],
        ),
        ("Event Coordinator", Field::Marketing, &["Party Planner"]),
        ("Merchandise Planner", Field::Operations, &["Allocation Planner"]),
        ("Psychologe", Field::Healthcare, &["Psychologin"]),
        ("Caregiver", Field::Healthcare, &["Community Support Worker"]),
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
        ("Programmatore", "Programmatrice"),
        ("Sviluppatore software", "Sviluppatrice software"),
        ("Educatore di asilo nido", "Educatrice di asilo nido"),
        ("Rechtsanwalt", "Anwältin"),
        ("Verkoper", "Verkoopster"),
        ("Leraar", "Lerares"),
        ("Verpleegkundige", "Verpleegster"),
    ] {
        let values = [value(man, woman, None), value(woman, man, None)];
        assert!(values.iter().all(|value| *value >= 4), "{man}, {woman}: {values:?}");
    }
}

/// The short form behind a name is no word that the resume lacks.
#[test]
fn a_name_said_once_again_says_nothing_new() {
    for (own, job, right) in [
        ("Registered Nurse", "Registered Nurse (RN)", 5),
        ("Registered Nurse", "Registered Nurse (RN) - Oncology", 4),
        ("Certified Nursing Assistant", "Certified Nursing Assistant (CNA)", 5),
        ("LCSW", "Licensed Clinical Social Worker (LCSW)", 5),
        ("Waiter", "Waiter/Waitress", 5),
    ] {
        assert_eq!(value(own, job, None), right, "{own}, {job}");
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
        ("National Accounts Manager", "Accounting Manager", Field::Finance),
        ("City Planner", "Merchandise Planner", Field::Operations),
        ("City Planner", "Workforce Planner", Field::Operations),
        ("City Planner", "Party Planner", Field::Marketing),
        ("Software Engineer", "Info Technology Analyst", Field::It),
        ("QA Engineer", "AI & Automation Engineer", Field::Software),
        ("QA Engineer", "Marketing Automation Engineer", Field::Marketing),
        ("Architect", "Naval Architect", Field::Engineering),
        // An "installatrice" is a technician in Italian, and a plumber in French.
        ("Field Service Technician", "Installateur", Field::Engineering),
    ] {
        let value = value(one, other, Some(field));
        assert!(value <= 2, "{one}, {other}: {value}");
    }
}

/// One word is not one work: who cuts hair does not dress people for a photo shoot, and who helps on a film set does not stand
/// at a machine. The field of the job says which it is, and without one it stays open.
#[test]
fn a_word_of_several_trades_is_not_the_same_work_in_each() {
    use Field::{Design, Engineering, Finance, Operations, Sales, Software};
    let table: &[(&str, &str, Option<Field>, u8)] = &[
        ("Hair Stylist", "Hairstylist", None, 5),
        ("Hair Stylist", "Stylist", Some(Sales), 1),
        ("Hair Stylist", "Stylist", None, 3),
        ("Hair Stylist", "Fashion Stylist", None, 1),
        ("Hair Stylist", "Food Stylist", None, 1),
        ("Fashion Stylist", "Personal Stylist", None, 4),
        ("Fashion Stylist", "Stylist", Some(Design), 4),
        ("Sales Associate", "Stylist", Some(Sales), 5),
        ("Machine Operator", "Production Assistant", Some(Operations), 5),
        ("Machine Operator", "Film Production Assistant", None, 1),
        ("Film Production Assistant", "Machine Operator", None, 1),
        ("Film Production Assistant", "Production Assistant", None, 3),
        ("Film Director", "Video Producer", None, 3),
        ("Film Director", "Director of Sales", Some(Sales), 1),
        ("Air Traffic Controller", "Air Traffic Control Specialist", None, 5),
        ("Air Traffic Controller", "Financial Controller", Some(Finance), 1),
        ("Financial Controller", "Traffic Controller", None, 1),
        ("Financial Controller", "Production Controller", None, 1),
        ("Financial Controller", "Corporate Controller", None, 4),
        ("Server", "Process Server", None, 1),
        ("Server", "Waiter", None, 5),
        ("Pizza Maker", "Pizza Cook", None, 5),
        ("Pizza Maker", "Chef", None, 3),
        ("Line Cook", "Cook", None, 5),
        ("DJ", "Disc Jockey", None, 5),
        ("DJ", "Pianist", None, 2),
        ("Pianist", "Guitarist", None, 2),
        ("Pianist", "Musician", None, 3),
        ("Musician", "Pianist", None, 3),
        ("Singer", "Vocalist", None, 5),
        ("Grinder", "CNC Programmer", None, 2),
        ("CNC Operator", "CNC Programmer", None, 3),
        ("CNC Operator", "Machinist", None, 5),
        ("Machinist", "Rectifieur", None, 5),
        ("CNC Programmer", "Machinist", None, 4),
        ("CNC Machinist", "CNC Machinist / Programmer", None, 4),
        ("CNC Machinist / Programmer", "CNC Programmer", None, 4),
        ("CNC Machinist / Programmer", "CNC Machinist", None, 4),
        ("CNC Machinist", "CNC Programmer/Operator", None, 4),
        ("CNC Programmer", "CNC Operator cum Programmer", None, 4),
        ("Accounting Manager", "Accounts Manager", Some(Finance), 4),
        ("Accounting Manager", "Accounts Manager", Some(Sales), 1),
        ("Reliability Engineer", "Site Reliability Engineer", Some(Software), 4),
        ("Reliability Engineer", "Maintenance Engineer", Some(Engineering), 3),
        (
            "Site Reliability Engineer",
            "Reliability Engineer",
            Some(Engineering),
            1,
        ),
        ("Auto Mechanic", "Técnico Mecânico", Some(Engineering), 3),
        ("Design Lead", "Design Manager", Some(Design), 5),
        ("Design Lead", "Mechanical Engineer", Some(Engineering), 1),
        ("Controls Engineer", "PLC Technician", Some(Engineering), 3),
        ("Automation Technician", "PLC Technician", Some(Engineering), 5),
    ];
    let wrong: Vec<_> = table
        .iter()
        .map(|&(one, other, field, right)| (one, other, value(one, other, field), right))
        .filter(|(_, _, value, right)| value != right)
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// People are asked for papers of their own there, which is no work for the one who makes such papers.
#[test]
fn to_hand_in_ones_own_papers_is_no_work_in_a_laboratory() {
    let job = "Health Lab Test Results - Freelance Document Data Contributor";
    for own in ["Lab Technician", "Medical Laboratory Technician", "Data Annotator"] {
        assert!(value(own, job, None) <= 2, "{own}");
    }
    assert_eq!(value("Study Participant", "Research Participant", None), 5);
}

/// Who helps, assists or still learns cannot take the job of the one who has the licence, and a licence for one work is none
/// for another. A 3 is for what someone could do next month. Who has more than the job asks for can take it, and sees a 4.
#[test]
fn work_that_needs_another_licence_is_not_the_same_work() {
    let table: &[(&str, &[(&str, u8)])] = &[
        (
            "Electrical Helper",
            &[
                ("Electrician Helper", 5),
                ("Journeyman Electrician", 3),
                ("Master Electrician", 2),
            ],
        ),
        (
            "Apprentice Electrician",
            &[("Journeyman Electrician", 4), ("Master Electrician", 3)],
        ),
        (
            "Journeyman Electrician",
            &[("Electrician", 5), ("Master Electrician", 3), ("Electrical Helper", 3)],
        ),
        ("Plumber's Helper", &[("Plumber", 3), ("Master Plumber", 2)]),
        ("Master Electrician", &[("Journeyman Electrician", 4), ("Lineman", 3)]),
        ("Mason Tender", &[("Mason", 3)]),
        ("Rigger", &[("Tower Crane Operator", 3)]),
        ("Mechanical Technician", &[("Mechanical Engineer", 2)]),
        ("Architectural Designer", &[("Registered Architect", 3)]),
        ("Survey Technician", &[("Land Surveyor", 3)]),
        (
            "Registered Nurse",
            &[
                ("Staff Nurse", 5),
                ("Licensed Practical Nurse", 3),
                ("Nurse Practitioner", 2),
                ("Nurse Anesthetist", 2),
                ("Midwife", 2),
            ],
        ),
        ("Student Nurse", &[("Registered Nurse", 3), ("Nursing Assistant", 3)]),
        (
            "CNA",
            &[
                ("Certified Nursing Assistant", 5),
                ("Medication Aide", 3),
                ("Registered Nurse", 2),
            ],
        ),
        ("Medication Aide", &[("Certified Nursing Assistant", 4)]),
        (
            "Altenpfleger",
            &[("Pflegefachkraft", 5), ("Altenpflegehelfer", 2), ("Betreuungskraft", 2)],
        ),
        ("Medical Assistant", &[("CMA", 5), ("Physician Assistant", 1)]),
        ("Assistenzarzt", &[("Assistenzärztin", 5), ("Oberarzt", 3)]),
        ("Neurosurgeon", &[("Orthopedic Surgeon", 2)]),
        ("Endodontist", &[("Orthodontist", 2)]),
        (
            "Medical Laboratory Technician",
            &[("MLT", 5), ("Medical Technologist", 3), ("Cytotechnologist", 2)],
        ),
        (
            "X-Ray Technician",
            &[
                ("Radiographer", 5),
                ("MRI Technologist", 3),
                ("Nuclear Medicine Technologist", 2),
                ("Sonographer", 2),
            ],
        ),
        (
            "CT Technologist",
            &[("Radiologic Technologist", 4), ("MRI Technologist", 3)],
        ),
        (
            "OT Assistant",
            &[
                ("Occupational Therapy Assistant", 4),
                ("Surgical Technologist", 4),
                ("Occupational Therapist", 2),
            ],
        ),
        (
            "Physical Therapist Assistant",
            &[("Physical Therapist", 2), ("Physical Therapy Aide", 2)],
        ),
        (
            "Hearing Aid Specialist",
            &[("Hearing Instrument Specialist", 5), ("Audiologist", 2)],
        ),
        (
            "Dental Office Manager",
            &[("Medical Office Manager", 5), ("Hospital Administrator", 2)],
        ),
        (
            "Pharmacy Technician",
            &[("Pharmacy Assistant", 4), ("Pharmacist", 2), ("Cashier", 1)],
        ),
        ("Pharmacy Assistant", &[("Pharmacy Technician", 3)]),
        (
            "Veterinary Assistant",
            &[("Veterinary Technician", 3), ("Veterinarian", 1)],
        ),
        ("Veterinary Technician", &[("Veterinary Assistant", 4)]),
        (
            "Social Service Assistant",
            &[("Case Manager", 3), ("Medical Social Worker", 2), ("LCSW", 2)],
        ),
        ("LCSW", &[("Social Worker", 4)]),
        ("Social Worker", &[("LCSW", 3)]),
        (
            "Substance Abuse Counselor",
            &[("Addiction Counselor", 5), ("Marriage and Family Therapist", 2)],
        ),
        (
            "Therapist",
            &[("Mental Health Counselor", 5), ("LMFT", 5), ("Psychologist", 2)],
        ),
        ("Library Clerk", &[("Library Assistant", 5), ("Librarian", 2)]),
        ("Teacher Assistant", &[("Paraprofessional", 5), ("Teacher", 2)]),
        (
            "Preschool Teacher",
            &[
                ("Toddler Teacher", 5),
                ("Professor de Educação Infantil", 5),
                ("Kindergarten Teacher", 3),
            ],
        ),
        ("Kindergarten Teacher", &[("Preschool Teacher", 4)]),
        ("Elementary School Teacher", &[("Substitute Teacher", 4)]),
        ("Substitute Teacher", &[("Elementary School Teacher", 2)]),
        ("Nanny", &[("Kinderpfleger", 3), ("Auxiliaire de puériculture", 3)]),
        ("Kinderpfleger", &[("Kinderpflegerin", 5), ("Nanny", 4)]),
        ("School Coordinator", &[("Principal", 1), ("Dean", 1)]),
        ("Principal", &[("School Principal", 5), ("Dean", 2)]),
        ("Customs Officer", &[("Border Patrol Agent", 5), ("Detective", 2)]),
        (
            "Accounts Assistant",
            &[("Accounting Clerk", 5), ("Accountant", 3), ("CPA", 2)],
        ),
        (
            "CPA",
            &[
                ("Accountant", 4),
                ("Tax Preparer", 4),
                ("Bookkeeper", 3),
                ("Auditor", 3),
            ],
        ),
        ("Steuerfachangestellte", &[("Steuerberater", 2)]),
        ("Paralegal", &[("Lawyer", 2)]),
        ("Loan Processor", &[("Loan Officer", 3)]),
        ("Security Officer", &[("Armed Security Officer", 3)]),
        ("Armed Security Officer", &[("Security Officer", 4)]),
        ("Waiter", &[("Server", 5)]),
    ];
    for (own, jobs) in table {
        let found: Vec<(&str, u8)> = jobs.iter().map(|(job, _)| (*job, value(own, job, None))).collect();
        assert_eq!(found, *jobs, "for a {own}");
    }
}

/// An employer may ask to see a certificate, and a program is one that somebody knows or does not. So nobody is said to have
/// one because they have another of its kind.
#[test]
fn who_has_one_of_a_kind_is_not_said_to_have_the_others() {
    for (own, asked, has) in [
        ("First aid", "BLS", false),
        ("First aid", "CPR", false),
        ("CPR", "First aid", false),
        ("CPR", "BLS", false),
        ("BLS certification", "CPR", true),
        ("Basic Life Support", "BLS", true),
        ("ACLS", "BLS", true),
        ("Erste Hilfe", "First aid", true),
        ("3ds Max", "Blender", false),
        ("Maya", "Cinema 4D", false),
        ("Blender", "3D modeling", true),
        ("Autodesk Maya", "Maya", true),
        ("Final Cut Pro", "Premiere Pro", false),
        ("DaVinci Resolve", "Video editing", true),
        // A level of safety in aviation, and two short words of Italian.
        ("Architetto presso lo studio dal 2015 a oggi", "DAL A", false),
        ("Avionics software at DAL A", "DAL A", true),
        ("DO-178C", "DAL A", false),
    ] {
        let resume = ResumeFacts {
            skills: vec![own.into()],
            text: own.into(),
            ..ResumeFacts::default()
        };
        let job = Opening {
            title: "Specialist",
            skills: &[asked.into()],
            ..Opening::default()
        };
        let fit = Matcher::new(&resume).compare(&job);
        assert_eq!(fit.has == [asked], has, "{own}: {fit:?}");
    }
}
