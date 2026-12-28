//! What is taken from a resume, and what is left where it is.

use contract::{Certificate, Project, ResumeDocument, School, Skill, Work};
use garde::Validate;
use matching::facts_from;

const THIS_YEAR: i32 = 2026;

fn job(position: &str, name: &str, start: &str, end: &str) -> Work {
    let date = |date: &str| Some(date.to_owned()).filter(|date| !date.is_empty());
    Work {
        position: position.into(),
        name: name.into(),
        start_date: date(start),
        end_date: date(end),
        ..Work::default()
    }
}

fn studies(study_type: &str, area: &str, end: &str) -> School {
    School {
        study_type: Some(study_type.into()),
        area: Some(area.into()),
        end_date: Some(end.into()),
        ..School::default()
    }
}

fn resume(work: &[Work]) -> ResumeDocument {
    ResumeDocument {
        work: work.to_vec(),
        ..ResumeDocument::default()
    }
}

fn titles(document: &ResumeDocument) -> Vec<String> {
    facts_from(document, THIS_YEAR).titles
}

fn years(work: &[Work]) -> Option<i64> {
    facts_from(&resume(work), THIS_YEAR).years
}

#[test]
fn nothing_in_the_facts_says_who_it_is() {
    let mut document = resume(&[Work {
        location: Some("4 Orchard Lane, Dayton".into()),
        highlights: vec![
            "Mirela Vantongeren trained nine nurses.".into(),
            "Wrote the ward's guide, see https://vantongeren.example/guide or mirela@vantongeren.example".into(),
            "On call at +1 (937) 555-0164.".into(),
        ],
        ..job("Registered Nurse", "Lakeside Clinic", "2019-03", "")
    }]);
    document.basics.name = "Mirela Vantongeren".into();
    document.basics.email = Some("mirela@vantongeren.example".into());
    document.basics.phone = Some("+1 937 555 0164".into());
    document.basics.url = Some("https://vantongeren.example".into());
    document.basics.summary =
        Some("I am Mirela, a nurse since 2019.\nReferences: Dr. Odalys Brankovic, 937 555 0111".into());
    document.basics.location.city = Some("Dayton".into());
    document.basics.location.region = Some("OH".into());
    document.basics.location.country_code = Some("us".into());
    document.projects = vec![Project {
        name: "Vantongeren's handbook".into(),
        ..Project::default()
    }];
    let facts = facts_from(&document, THIS_YEAR);
    let all = format!("{facts:?}").to_lowercase();
    for private in [
        "mirela",
        "vantongeren",
        "@",
        "example",
        "0164",
        "0111",
        "odalys",
        "brankovic",
        "orchard",
    ] {
        assert!(!all.contains(private), "{private} is in {all}");
    }
    assert!(facts.text.contains("trained nine nurses"), "{}", facts.text);
    assert_eq!(
        (facts.place.as_deref(), facts.country.as_deref()),
        (Some("Dayton, OH"), Some("US"))
    );
}

#[test]
fn titles_go_from_the_newest_to_the_oldest_and_stand_there_once() {
    let document = resume(&[
        job("Waiter", "Blue Door", "2012-05", "2014-02"),
        job("Software Engineer", "Tidewater", "2021-01", ""),
        job("Junior Developer", "Pinemark", "2016-06", "2018-12"),
        job("software engineer", "Quarry", "2019-01", "2020-12"),
    ]);
    assert_eq!(titles(&document), ["Software Engineer", "Junior Developer", "Waiter"]);
}

#[test]
fn what_they_call_themselves_comes_first_when_it_is_a_title() {
    let labelled = |label: &str| {
        let mut document = resume(&[job("Barista", "Blue Door", "2020-01", "")]);
        document.basics.label = Some(label.into());
        titles(&document)
    };
    assert_eq!(labelled("Web Developer"), ["Web Developer", "Barista"]);
    assert_eq!(labelled("Curious, kind and always on time"), ["Barista"]);
}

#[test]
fn titles_in_capitals_are_written_like_the_others() {
    let title = |title: &str| titles(&resume(&[job(title, "Quarry", "2020-01", "")])).remove(0);
    assert_eq!(title("SENIOR ACCOUNTANT (AP & AR)"), "Senior Accountant (AP & AR)");
    assert_eq!(title("HEAD OF HR"), "Head of HR");
    assert_eq!(title("RN"), "RN");
    assert_eq!(title("iOS Developer"), "iOS Developer");
}

/// Many resumes put the company where others put the title, and a reader of files cannot always tell.
#[test]
fn a_company_and_a_title_that_changed_places_change_back() {
    let document = resume(&[job("Harbor & Finch", "Warehouse Associate", "2020-01", "")]);
    assert_eq!(titles(&document), ["Warehouse Associate"]);
}

/// Both are as new as the other, which only the whole title says.
#[test]
fn two_titles_beside_a_slash_stay_together() {
    for (title, kept) in [
        ("Barista / Shift Supervisor", "Barista / Shift Supervisor"),
        ("Owner / Operator", "Owner"),
    ] {
        assert_eq!(titles(&resume(&[job(title, "Northwind", "2021-03", "")])), [kept]);
    }
}

#[test]
fn a_title_is_kept_without_the_company() {
    let document = |label: &str, title: &str, name: &str| {
        let mut document = resume(&[job(title, name, "2021-03", "")]);
        document.basics.label = Some(label.into());
        titles(&document)
    };
    for (label, title, name, kept) in [
        (
            "Registered Nurse at Mercy Lakes Hospital",
            "Registered Nurse",
            "Mercy Lakes Hospital",
            vec!["Registered Nurse"],
        ),
        (
            "",
            "Research Scientist, Tidewater Oncology",
            "Tidewater Oncology",
            vec!["Research Scientist"],
        ),
        (
            "",
            "Consultant for Northwind (Payroll)",
            "Northwind",
            vec!["Consultant (Payroll)"],
        ),
        ("", "Baker", "Baker", vec!["Baker"]),
        // The name of a company can be what the work is about.
        (
            "",
            "Senior Tidewater Developer",
            "Tidewater",
            vec!["Senior Tidewater Developer"],
        ),
        ("", "Personal Banker", "Bank", vec!["Personal Banker"]),
        (
            "",
            "Nursing Assistant, Home Care",
            "Home Care",
            vec!["Nursing Assistant"],
        ),
        ("", "Physical Therapist", "Therapist", vec!["Physical Therapist"]),
    ] {
        assert_eq!(document(label, title, name), kept, "{label} {title}");
    }
}

#[test]
fn a_title_is_kept_without_the_town() {
    let mut document = resume(&[
        Work {
            location: Some("Dayton, OH".into()),
            ..job("Registered Nurse, Dayton", "Lakeside Clinic", "2021-03", "")
        },
        job("Nurse Manager - Kettering", "Hillcrest", "2019-03", "2021-02"),
    ]);
    document.basics.location.city = Some("Kettering".into());
    assert_eq!(titles(&document), ["Registered Nurse", "Nurse Manager"]);
}

/// Leave, a career break, a sabbatical and care for one's own family are no work: what they did before is still their work, and
/// the time is no time of work.
#[test]
fn leave_is_no_work() {
    let nurse = job("Registered Nurse", "Lakeside Clinic", "2014-01", "2021-01");
    for (title, name) in [
        ("Parental Leave", ""),
        ("Full-time Parent", ""),
        ("Stay-at-home Mom", ""),
        ("Full-time parenting", "Career Break"),
        ("Sabbatical", "Travel in South America"),
        ("Career break to care for my mother", ""),
        ("Elternzeit (drei Kinder)", ""),
        ("Congé parental", ""),
        ("Excedencia por cuidado de hijos", ""),
        ("Licença-maternidade", ""),
        ("Congedo di maternità", ""),
        ("Ouderschapsverlof", ""),
        ("Family Caregiver", ""),
        ("Homemaker", "Self-employed"),
        ("Family Caregiver", "Own family"),
        ("Currently on sabbatical", ""),
        ("In Elternzeit", ""),
        ("Planned Career Break", "Quarry Design Partners"),
        ("Licencia de maternidad", ""),
        ("Congé maladie", ""),
    ] {
        let work = [job(title, name, "2021-01", ""), nurse.clone()];
        assert_eq!(titles(&resume(&work)), ["Registered Nurse"], "{title}");
        assert_eq!(years(&work), Some(7), "{title}");
    }
    for (title, name) in [
        ("Homemaker", "Harbor Home Care"),
        ("Family Caregiver", "Tidewater Family Services"),
        ("Caregiver", ""),
        ("Leave of Absence Coordinator", "Quarry"),
        ("Parental Leave Cover, Teacher", "Pinemark School"),
        ("Family Leave Specialist", "Quarry"),
        ("Family Caregiver", "Private household"),
        ("Homemaker", "Private client"),
        ("Maternity Leave Replacement", "Pinemark School"),
    ] {
        let work = [job(title, name, "2021-01", ""), nurse.clone()];
        assert_eq!(titles(&resume(&work)), [title, "Registered Nurse"], "{title}");
    }
}

/// Who cared for their family for ten years and did nothing else looks for work in that. What someone learned in a leave
/// they can do.
#[test]
fn what_someone_did_in_a_leave_is_not_lost() {
    let caregiver = [job("Family Caregiver", "", "2014-01", "")];
    assert_eq!(titles(&resume(&caregiver)), ["Family Caregiver"]);
    let leave = Work {
        highlights: vec!["Learned Kubernetes and kept a licence active.".into()],
        ..job("Parental Leave", "", "2024-01", "")
    };
    let facts = facts_from(
        &resume(&[leave, job("Web Developer", "Northwind", "2019-01", "2023-12")]),
        THIS_YEAR,
    );
    assert_eq!(facts.titles, ["Web Developer"]);
    assert!(
        facts.text.contains("Kubernetes") && !facts.text.contains("Parental"),
        "{}",
        facts.text
    );
}

#[test]
fn studies_say_what_someone_starts_as() {
    let student = |work: &[Work], area, end| {
        let document = ResumeDocument {
            education: vec![studies("B.S.", area, end)],
            ..resume(work)
        };
        titles(&document)
    };
    let barista = [job("Barista", "Blue Door", "2024-01", "")];
    assert_eq!(
        student(&barista, "Computer Science", "2027-05"),
        ["Junior Software Engineer", "Barista"]
    );
    assert_eq!(student(&[], "Accounting", "2015-05"), ["Junior Accountant"]);
    // They work in what they studied, or left it long ago.
    let developer = [job("Web Developer", "Tidewater", "2024-01", "")];
    assert_eq!(student(&developer, "Computer Science", "2027-05"), ["Web Developer"]);
    assert_eq!(student(&barista, "Computer Science", "2014-05"), ["Barista"]);
}

/// A degree without a year may be an old one, and many work at something else than they studied.
#[test]
fn who_has_a_profession_does_not_start_anew_after_their_studies() {
    let with = |work: &[Work], area, end: Option<&str>| {
        let school = School {
            end_date: end.map(str::to_owned),
            ..studies("BA", area, "")
        };
        titles(&ResumeDocument {
            education: vec![school],
            ..resume(work)
        })
    };
    let success = [job("Customer Success Manager", "Tidewater", "2017-03", "")];
    let store = [job("Store Manager", "Quarry Market", "2014-06", "")];
    let nurse = [job("Registered Nurse", "Lakeside Clinic", "2016-05", "")];
    assert_eq!(with(&success, "Communications", None), ["Customer Success Manager"]);
    assert_eq!(with(&store, "Psychology", None), ["Store Manager"]);
    // They learn beside the work they have.
    assert_eq!(
        with(&nurse, "Business Administration", Some("2026-05")),
        ["Registered Nurse"]
    );
    // Work of a few years that students do beside their studies says that the studies are new.
    let cashier = [job("Cashier", "Quarry Market", "2024-08", "")];
    assert_eq!(
        with(&cashier, "Computer Science", None),
        ["Junior Software Engineer", "Cashier"]
    );
    let for_long = [job("Cashier", "Quarry Market", "2009-08", "")];
    assert_eq!(with(&for_long, "Computer Science", None), ["Cashier"]);
    // Who gave up a profession to study starts in the new one.
    let teacher = [job("High School Teacher", "Pinemark School", "2015-08", "2025-06")];
    assert_eq!(
        with(&teacher, "Web Development", Some("2026-05")),
        ["Junior Software Engineer", "High School Teacher"]
    );
    // Who still studies may teach or help in an office until then, and who is done has chosen their work.
    let with_a_job = |title, end| {
        with(
            &[job(title, "Lakeside School", "2024-09", "")],
            "Computer Science",
            Some(end),
        )
    };
    for title in ["Math Tutor", "Teaching Assistant", "Shift Supervisor"] {
        assert_eq!(with_a_job(title, "2027-05"), ["Junior Software Engineer", title]);
    }
    assert_eq!(with_a_job("HR Coordinator", "2025-05"), ["HR Coordinator"]);
    // Work in the same line is not yet the work that they study for.
    let two_jobs = [
        job("Peer Tutor", "Lakeside College", "2025-09", ""),
        job("Analyst, Student Investment Fund", "Lakeside College", "2025-01", ""),
    ];
    assert_eq!(
        with(&two_jobs, "Economics", Some("2028-05")),
        [
            "Junior Financial Analyst",
            "Peer Tutor",
            "Analyst, Student Investment Fund"
        ]
    );
}

/// Who learns more in the work they have still has that work, and nothing more before the end when it is a step to the next.
#[test]
fn who_studies_in_their_own_line_keeps_the_work_they_have() {
    let student = |title, area| {
        let work = [job(title, "Northwind", "2024-03", "")];
        titles(&ResumeDocument {
            education: vec![studies("BSc", area, "2027-05")],
            ..resume(&work)
        })
    };
    assert_eq!(student("Nursing Assistant", "Nursing"), ["Nursing Assistant"]);
    assert_eq!(student("Bookkeeper", "Accounting"), ["Bookkeeper"]);
    assert_eq!(
        student("Electrician", "Electrical Engineering"),
        ["Junior Electrical Engineer / Electrician"]
    );
}

/// "Owner" says that a business is their own, and not what they do there.
#[test]
fn the_name_of_a_business_says_what_its_owner_does() {
    let owner = |position: &str, business: &str, did: &str| {
        let work = Work {
            highlights: vec![did.into()],
            ..job(position, business, "2014-01", "")
        };
        titles(&resume(&[work])).remove(0)
    };
    assert_eq!(
        owner("Owner/Operator", "Lind's Corner Bakery", "Baked 300 loaves a day."),
        "Baker"
    );
    assert_eq!(
        owner("Owner", "Halvorsen Plumbing & Heating", "Fitted 40 kitchens a year."),
        "Plumber"
    );
    assert_eq!(
        owner("Co-Owner", "The Blue Door Restaurant", "Ran a team of nine."),
        "Restaurant manager"
    );
    assert_eq!(
        owner("Owner/Operator", "Halvorsen LLC", "Hauled freight in twelve states."),
        "Truck driver"
    );
    assert_eq!(
        owner("Owner/Operator", "Halvorsen LLC", "Sold more each year."),
        "Owner"
    );
    assert_eq!(
        owner("Product Owner", "Tidewater Bakery", "Wrote stories."),
        "Product Owner"
    );
    for (position, business, did, work) in [
        (
            "Owner",
            "Green Acre Landscaping",
            "Hauled mulch and stone.",
            "Landscaper",
        ),
        ("Owner", "Mira Candles", "Cut freight costs by a third.", "Owner"),
        ("Small Business Owner", "Lind's Corner Bakery", "Baked bread.", "Baker"),
        ("Sole Proprietor", "Bakery", "Baked bread.", "Baker"),
        // The first word can be a name, and a practice is not run by its assistant.
        ("Owner", "Baker Law Group", "Won 40 cases.", "Lawyer"),
        ("Owner", "Lakeside Dental", "Saw 30 patients a day.", "Owner"),
        ("Inhaberin", "Lind GmbH", "Zehn Mitarbeiter.", "Inhaberin"),
        (
            "Owner, Lind's Corner Bakery",
            "Lind's Corner Bakery",
            "Baked bread.",
            "Baker",
        ),
    ] {
        assert_eq!(owner(position, business, did), work, "{position} of {business}");
    }
    let hauler = ResumeDocument {
        skills: vec![Skill {
            name: "CDL Class A".into(),
            ..Default::default()
        }],
        ..resume(&[job("Owner Operator", "Halvorsen LLC", "2014-01", "")])
    };
    assert_eq!(titles(&hauler), ["Truck driver"]);
}

#[test]
fn years_at_the_same_time_count_once() {
    let first = job("Cook", "Blue Door", "2016-01", "2020-01");
    let within = job("Baker", "Quarry", "2017-01", "2018-01");
    let longer = job("Baker", "Quarry", "2019-01", "2022-01");
    let later = job("Cook", "Tidewater", "2024-07", "");
    assert_eq!(years(std::slice::from_ref(&first)), Some(4));
    assert_eq!(years(&[first.clone(), within]), Some(4));
    assert_eq!(years(&[first.clone(), longer.clone()]), Some(6));
    // The years between two jobs are not years of work, and a job without an end goes on.
    assert_eq!(years(&[later, longer, first]), Some(8));
    assert_eq!(years(&[job("Cook", "Blue Door", "2016", "2019")]), Some(3));
    assert_eq!(years(&[job("Cook", "Blue Door", "", "")]), None);
    assert_eq!(years(&[job("Cook", "Blue Door", "2020-01", "2016-01")]), None);
    assert_eq!(years(&[]), None);
}

#[test]
fn skills_and_the_text_hold_what_a_job_can_ask_for() {
    let mut document = resume(&[Work {
        highlights: vec!["Baked for 200 guests a day.".into()],
        ..job("Baker", "Quarry", "2020-01", "")
    }]);
    document.skills = vec![
        Skill {
            name: "Baking".into(),
            keywords: vec!["Sourdough".into(), "Pastry".into(), "sourdough".into()],
        },
        Skill {
            name: "Food safety".into(),
            keywords: vec![],
        },
    ];
    document.education = vec![studies("Diploma", "Hospitality", "2019-06")];
    document.certificates = vec![Certificate {
        name: "Food handler card".into(),
        ..Certificate::default()
    }];
    let facts = facts_from(&document, THIS_YEAR);
    assert_eq!(facts.skills, ["Sourdough", "Pastry", "Food safety"]);
    for said in [
        "Baker",
        "200 guests",
        "Baking",
        "Diploma Hospitality",
        "Food handler card",
    ] {
        assert!(facts.text.contains(said), "{said} is not in {:?}", facts.text);
    }
}

/// The biggest resume there can be.
#[test]
fn facts_stay_within_their_limits() {
    let long = "Überprüfung ".repeat(30);
    let mut work = job(&long, "Quarry", "1950-01", "");
    work.highlights = vec![long.repeat(2); 20];
    let mut document = resume(
        &(0..30)
            .map(|nth| Work {
                position: format!("{nth} {long}"),
                ..work.clone()
            })
            .collect::<Vec<_>>(),
    );
    let skills = (0..20).map(|group| Skill {
        name: long.clone(),
        keywords: (0..60)
            .map(|nth| format!("Skill {group} {nth}"))
            .chain([long.clone()])
            .collect(),
    });
    document.skills = skills.collect();
    document.basics.location.city = Some(long.clone());
    document.basics.location.country_code = Some("D".into());
    let facts = facts_from(&document, THIS_YEAR);
    facts.validate().unwrap();
    assert_eq!(
        (facts.titles.len(), facts.skills.len(), facts.years),
        (12, 100, Some(60))
    );
    assert_eq!(facts.country, None);
    facts_from(&ResumeDocument::default(), THIS_YEAR).validate().unwrap();
}
