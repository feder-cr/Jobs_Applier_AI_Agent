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

/// One word is not one work: who cuts hair does not dress people for a photo shoot, and who helps on a film set does not stand
/// at a machine. The field of the job says which it is, and without one it stays open.
#[test]
fn a_word_of_several_trades_is_not_the_same_work_in_each() {
    use Field::{Design, Finance, Operations, Sales};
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
        ("Singer", "Vocalist", None, 5),
        ("Grinder", "CNC Programmer", None, 2),
        ("CNC Operator", "CNC Programmer", None, 3),
        ("CNC Operator", "Machinist", None, 5),
        ("Machinist", "Rectifieur", None, 5),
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
/// for another. A 3 is for what someone could do next month.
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
        ("Pharmacy Technician", &[("Pharmacy Assistant", 3), ("Pharmacist", 2)]),
        (
            "Veterinary Assistant",
            &[("Veterinary Technician", 3), ("Veterinarian", 1)],
        ),
        (
            "Social Service Assistant",
            &[("Case Manager", 3), ("Medical Social Worker", 2), ("LCSW", 2)],
        ),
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
            &[("Toddler Teacher", 5), ("Kindergarten Teacher", 3)],
        ),
        ("School Coordinator", &[("Principal", 1), ("Dean", 1)]),
        ("Principal", &[("School Principal", 5), ("Dean", 2)]),
        ("Customs Officer", &[("Border Patrol Agent", 5), ("Detective", 2)]),
        (
            "Accounts Assistant",
            &[("Accounting Clerk", 5), ("Accountant", 3), ("CPA", 2)],
        ),
        ("CPA", &[("Accountant", 4)]),
        ("Steuerfachangestellte", &[("Steuerberater", 2)]),
        ("Paralegal", &[("Lawyer", 2)]),
        ("Loan Processor", &[("Loan Officer", 3)]),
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
