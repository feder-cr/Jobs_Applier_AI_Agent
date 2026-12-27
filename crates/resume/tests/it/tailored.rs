use contract::{Certificate, Place, Project, ResumeDocument, Skill, Spoken, WebProfile};
use resume::check_tailored;
use resume::samples::{buyer, engineer, nurse};

/// The problems found when a copy of the resume is changed, each as its path and its words.
fn problems(base: &ResumeDocument, edit: impl FnOnce(&mut ResumeDocument)) -> Vec<(String, String)> {
    let mut copy = base.clone();
    edit(&mut copy);
    let problems = check_tailored(base, &copy).into_iter();
    problems
        .map(|problem| match problem.at {
            Place::Path(path) => (path, problem.message),
            Place::FieldId(_) => panic!("a resume has no form"),
        })
        .collect()
}

fn messages(base: &ResumeDocument, edit: impl FnOnce(&mut ResumeDocument)) -> Vec<String> {
    problems(base, edit).into_iter().map(|(_, message)| message).collect()
}

fn paths(base: &ResumeDocument, edit: impl FnOnce(&mut ResumeDocument)) -> Vec<String> {
    problems(base, edit).into_iter().map(|(path, _)| path).collect()
}

/// The problems with another wording of one line.
fn reword(base: &ResumeDocument, job: usize, line: usize, text: &str) -> Vec<String> {
    messages(base, |copy| copy.work[job].highlights[line] = text.into())
}

fn not_there(name: &str) -> String {
    format!("“{name}” is not in your resume.")
}

#[test]
fn a_resume_left_as_it_is_has_no_problems() {
    for person in [nurse(), engineer(), buyer()] {
        assert_eq!(check_tailored(&person, &person), []);
    }
}

#[test]
fn other_words_for_the_same_facts_are_fine() {
    let (engineer, nurse, buyer) = (&engineer(), &nurse(), &buyer());
    for (person, job, line, text) in [
        (
            engineer,
            0,
            0,
            "Split one billing service into four, so the median invoice run fell from 47 to 6 minutes for 1,900 customers.",
        ),
        (
            engineer,
            0,
            0,
            "Cut the median invoice run from 47 to 6 minutes (1900 customers) by leading the split of a single billing service.",
        ),
        (
            engineer,
            0,
            1,
            "Settlement workflow in Go and PostgreSQL: designed to be idempotent, it reconciled £1.2 billion of freight charges.",
        ),
        (
            engineer,
            0,
            2,
            "Moved traffic off a shared queue and rehearsed failover monthly, raising API availability to 99.95%.",
        ),
        (
            engineer,
            0,
            3,
            "Mentored 3 engineers, two of them promoted within 18 months.",
        ),
        (
            engineer,
            1,
            0,
            "Built a refund and chargeback flow in Java and Kafka for 340 merchants.",
        ),
        (
            engineer,
            1,
            1,
            "Reduced false fraud flags by 31 percent with one efficient screen of the 5 signals reviewers actually used.",
        ),
        (
            engineer,
            2,
            0,
            "Shipped a warehouse scanner app (C#, .NET) to sixty sites in Poland and Czechia.",
        ),
        (
            engineer,
            2,
            1,
            "Replaced nightly CSV imports with an event feed in NodeJS, making stock levels minutes old.",
        ),
        (
            engineer,
            4,
            1,
            "Wrote a one-page guide to the 5 most common support questions, which halved calls.",
        ),
        (
            nurse,
            0,
            0,
            "Emergency department triage of up to 40 patients per shift, 32 beds.",
        ),
        (
            nurse,
            0,
            1,
            "Rewrote the standing orders with 2 physicians, cutting the median time to first medication from 28 to 17 minutes.",
        ),
        (
            nurse,
            0,
            2,
            "Trained new nurses in sepsis screening, with 14 finishing the program.",
        ),
        (
            nurse,
            1,
            1,
            "Ran the monthly wound care workshop for the night team, with records in Epic.",
        ),
        (
            nurse,
            1,
            0,
            "Provided care on a surgical floor for 5 to 7 patients a shift.",
        ),
        (
            buyer,
            0,
            0,
            "Führung von 6 Einkäufern, Volumen 38 Millionen Euro im Jahr.",
        ),
        (
            buyer,
            0,
            1,
            "Frachtkosten um 11 Prozent gesenkt: Lieferungen aus Südtirol und Österreich gebündelt.",
        ),
        (buyer, 1, 1, "Preisverhandlungen mit 45 Erzeugern, jährlich."),
    ] {
        assert_eq!(reword(person, job, line, text), [""; 0], "{text}");
    }
}

#[test]
fn a_number_the_person_did_not_write_is_refused() {
    let (engineer, nurse, buyer) = (&engineer(), &nurse(), &buyer());
    // New, bigger, more exact, from another job, or a count of something else.
    for (person, job, line, text, number) in [
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow used by 400 merchants, in Java and Kafka.",
            "400",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow used by 340+ merchants, in Java and Kafka.",
            "340+",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow used by over 340 merchants, in Java and Kafka.",
            "over 340",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow used by 1,900 merchants, in Java and Kafka.",
            "1,900",
        ),
        (
            engineer,
            1,
            1,
            "Reduced false fraud flags by 31 points by giving reviewers the 5 signals they used.",
            "31",
        ),
        (
            engineer,
            0,
            1,
            "Designed a settlement workflow in Go and PostgreSQL that has reconciled $1.2bn of freight charges.",
            "$1.2bn",
        ),
        (
            engineer,
            0,
            1,
            "Designed a settlement workflow in Go and PostgreSQL that has reconciled 1.2bn of freight charges.",
            "1.2bn",
        ),
        (
            engineer,
            0,
            3,
            "Mentor five engineers; two were promoted within eighteen months.",
            "5",
        ),
        (
            engineer,
            3,
            2,
            "Set up the first automated deployment, so releases doubled from monthly to daily.",
            "2x",
        ),
        (
            engineer,
            3,
            0,
            "Moved a reporting stack of hundreds of queries into a tested pipeline for the finance team.",
            "hundreds",
        ),
        (
            engineer,
            3,
            0,
            "Moved a third of a reporting stack of 212 queries into a tested pipeline for the finance team.",
            "a third",
        ),
        (
            engineer,
            3,
            0,
            "Moved a quarter offline, then a reporting stack of 212 queries into a tested pipeline.",
            "a quarter",
        ),
        (
            nurse,
            0,
            0,
            "Triage 40 patients a shift in a 32-bed emergency department.",
            "40",
        ),
        (nurse, 1, 0, "Cared for 8 patients a shift on a surgical floor.", "8"), // 2018-08 is no 8
        (
            buyer,
            0,
            1,
            "Senkung der Frachtkosten um 15 % durch gebündelte Lieferungen aus Südtirol und Österreich.",
            "15 %",
        ),
    ] {
        let refused = "is not in what you wrote about this job. Keep every number as you wrote it.";
        assert_eq!(reword(person, job, line, text), [format!("“{number}” {refused}")]);
    }
}

#[test]
fn a_name_the_resume_does_not_have_is_refused() {
    let (engineer, nurse, buyer) = (&engineer(), &nurse(), &buyer());
    for (person, job, line, text, name) in [
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow for 340 merchants in Java, Kafka and Flink.",
            "Flink",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow for 340 merchants in Java and RabbitMQ.",
            "RabbitMQ",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow for 340 merchants in Java and rabbitmq.",
            "rabbitmq",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow for 340 merchants in Java and C++.",
            "C++",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow for 340 merchants in Java on S3.",
            "S3",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow for 340 merchants, Java and Kafka, for Stripe.",
            "Stripe",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow for 340 merchants, see evil.example.",
            "evil.example",
        ),
        (
            engineer,
            1,
            0,
            "Built the refund and chargeback flow for 340 merchants with machine learning.",
            "machine learning",
        ),
        (
            engineer,
            3,
            3,
            "Added request tracing in Python and R across eleven services.",
            "R",
        ),
        (
            nurse,
            0,
            0,
            "Triage up to 40 patients a shift in a 32-bed ICU emergency department.",
            "ICU",
        ),
        (
            nurse,
            1,
            1,
            "Ran the monthly wound care workshop in Word for the night team.",
            "Word",
        ),
        (
            buyer,
            0,
            2,
            "Einführung von Salesforce und SAP Ariba für 140 Lieferanten.",
            "Salesforce",
        ),
    ] {
        assert_eq!(reword(person, job, line, text), [not_there(name)]);
    }
}

#[test]
fn a_name_that_begins_a_line_is_noticed_too() {
    let line = |name: &str| format!("{name} request tracing in Python across eleven services.");
    let begins = "“Zipkin” is not in your resume. Begin with another word.";
    assert_eq!(reword(&engineer(), 3, 3, &line("Zipkin")), [begins]);
    assert_eq!(reword(&engineer(), 3, 3, &line("Kubernetes")), [""; 0]);
}

#[test]
fn a_plain_word_in_the_resume_is_no_proof_of_the_tool_with_the_same_name() {
    let mut base = nurse();
    base.work[1]
        .highlights
        .push("Helped the clinic go live with a swift intake process.".into());
    let found = reword(&base, 1, 2, "Helped the clinic go live with a Swift intake process.");
    assert_eq!(found, [not_there("Swift")]);
    let add = |skill: &str| problems(&base, |copy| copy.skills[1].keywords.push(skill.into()));
    assert_eq!(add("Go"), [("skills.1.keywords.2".into(), not_there("Go"))]);
    assert_eq!(add("Intake process"), []);
}

#[test]
fn a_bigger_claim_than_the_person_made_is_refused() {
    let (engineer, nurse) = (&engineer(), &nurse());
    for (person, job, line, text, claim) in [
        (
            engineer,
            1,
            0,
            "Led the refund and chargeback flow used by 340 merchants, in Java and Kafka.",
            "Led",
        ),
        (
            nurse,
            1,
            0,
            "Managed care for five to seven patients a shift on a surgical floor.",
            "Managed",
        ),
        (
            nurse,
            1,
            1,
            "Ran the monthly wound care workshop for the night team, as a top performer.",
            "top performer",
        ),
        (
            nurse,
            1,
            1,
            "Ran the award-winning monthly wound care workshop for the night team.",
            "award",
        ),
        (
            nurse,
            0,
            2,
            "Train new certified nurses on sepsis screening; 14 have finished the program.",
            "certified",
        ),
    ] {
        let more = format!("“{claim}” says more than what you wrote about this job does.");
        assert_eq!(reword(person, job, line, text), [more]);
    }
}

const NO_ORIGIN: &str = "This does not come from a line of this job. Rephrase one of its lines, each at most once.";

#[test]
fn a_line_has_to_come_from_a_line_of_the_same_job_and_each_gives_one() {
    let (nurse, engineer) = (nurse(), engineer());
    let elsewhere = &engineer.work[3].highlights[2];
    assert_eq!(
        reword(
            &nurse,
            1,
            1,
            "Improved patient satisfaction and communication with families."
        ),
        [NO_ORIGIN]
    );
    assert_eq!(reword(&engineer, 1, 2, elsewhere), [NO_ORIGIN]);
    assert_eq!(reword(&nurse, 1, 1, ""), [NO_ORIGIN]);
    let again = problems(&nurse, |copy| {
        let lines = &mut copy.work[0].highlights;
        *lines = vec![
            lines[0].clone(),
            "Triage of up to 40 patients in the emergency department.".into(),
            lines[1].clone(),
        ];
    });
    assert_eq!(again, [("work.0.highlights.1".into(), NO_ORIGIN.into())]);
}

#[test]
fn lines_skills_and_projects_may_change_places_or_be_left_out() {
    let less = problems(&engineer(), |copy| {
        copy.work[0].highlights.reverse();
        copy.work[0].highlights.pop();
        copy.work[3].highlights.clear();
        copy.skills.reverse();
        copy.skills.pop();
        copy.skills[0].keywords.reverse();
        copy.skills[0].keywords.pop();
        copy.projects.clear();
        copy.basics.summary = None;
        copy.basics.label = None;
    });
    assert_eq!(less, []);
}

#[test]
fn every_fact_stays_and_the_problem_names_its_place_and_what_belongs_there() {
    let text = |text: &str| Some(text.to_owned());
    let mut found = problems(&engineer(), |copy| {
        copy.work[0].name = "Northmoor Freight Group".into();
        copy.work[1].position = "Senior Backend Engineer".into();
        copy.work[2].start_date = text("2016-07");
        copy.work[2].location = None;
        copy.work[0].end_date = text("2025-01");
        copy.education[1].score = text("5.0");
        copy.education[0].study_type = text("PhD");
        copy.certificates[0].name = "AWS Certified Developer".into();
        copy.languages[2].fluency = text("C2");
        copy.basics.email = text("someone.else@example.com");
        copy.basics.location.city = text("Berlin");
        copy.basics.profiles[1].url = "https://github.com/someone-else".into();
        copy.projects[0].url = text("https://evil.example");
    });
    found.sort();
    let stays = |path: &str, fact: &str| (path.to_owned(), format!("This has to stay “{fact}”."));
    let empty = |path: &str| {
        (
            path.to_owned(),
            "Your resume says nothing here. Leave it empty.".to_owned(),
        )
    };
    let expected = [
        stays("basics.email", "zofia.wojcik@example.com"),
        stays("basics.location.city", "London"),
        stays("basics.profiles.1.url", "https://github.com/example-zofia"),
        stays("certificates.0.name", "AWS Certified Solutions Architect, Professional"),
        stays("education.0.studyType", "MSc"),
        empty("education.1.score"),
        stays("languages.2.fluency", "B2"),
        stays("projects.0.url", "https://github.com/example-zofia/ledgerfmt"),
        empty("work.0.endDate"),
        stays("work.0.name", "Northmoor Freight Ltd"),
        stays("work.1.position", "Backend Engineer"),
        stays("work.2.location", "Kraków, Poland"),
        stays("work.2.startDate", "2017-07"),
    ];
    assert_eq!(found, expected);
}

#[test]
fn nothing_is_added_to_a_list_of_facts_taken_from_it_or_put_in_another_order() {
    let engineer = &engineer();
    assert_eq!(paths(engineer, |copy| copy.work.push(nurse().work.remove(0))), ["work"]);
    assert_eq!(paths(engineer, |copy| drop(copy.work.pop())), ["work"]);
    assert_eq!(paths(engineer, |copy| drop(copy.education.pop())), ["education"]);
    let certificate = Certificate {
        name: "CKA".into(),
        ..Certificate::default()
    };
    assert_eq!(
        paths(engineer, |copy| copy.certificates.push(certificate)),
        ["certificates"]
    );
    let french = Spoken {
        language: "French".into(),
        fluency: None,
    };
    assert_eq!(paths(engineer, |copy| copy.languages.push(french)), ["languages"]);
    let link = WebProfile {
        network: "X".into(),
        url: "x.example".into(),
    };
    assert_eq!(
        paths(engineer, |copy| copy.basics.profiles.push(link)),
        ["basics.profiles"]
    );
    let raft = Project {
        name: "raft".into(),
        ..Project::default()
    };
    assert_eq!(paths(engineer, |copy| copy.projects.push(raft)), ["projects.1"]);
    assert!(paths(engineer, |copy| copy.work.reverse()).contains(&"work.0.name".into()));
}

#[test]
fn a_skill_has_to_be_in_the_resume_in_the_list_or_in_a_sentence_however_it_is_written() {
    let skills = |keywords: &[&str]| {
        let keywords = keywords.iter().map(|&skill| skill.into()).collect();
        messages(&engineer(), |copy| {
            copy.skills = vec![Skill {
                name: "Systems".into(),
                keywords,
            }]
        })
    };
    let written = [
        "kafka",
        "Postgresql",
        "Node.js",
        "NodeJS",
        ".NET",
        "Request tracing",
        "CSV",
        "GO",
    ];
    assert_eq!(skills(&written), [""; 0]);
    let refused = skills(&["Postgres", "Rust", "Azure", "Request"]);
    assert_eq!(refused, ["Postgres", "Rust", "Azure"].map(not_there));
    assert_eq!(skills(&["Java and Kafka expert", "C++", "C"]).len(), 3);
    let group = Skill {
        name: "Cloud".into(),
        keywords: Vec::new(),
    };
    let message = "“Cloud” is not one of the groups of skills in your resume.";
    assert_eq!(
        problems(&engineer(), |copy| copy.skills.push(group)),
        [("skills.3.name".into(), message.into())]
    );
}

#[test]
fn the_headline_is_one_the_person_has_had() {
    let label = |text: &str| paths(&engineer(), |copy| copy.basics.label = Some(text.into()));
    assert_eq!(label("Backend Engineer"), [""; 0]);
    assert_eq!(label("Staff Engineer"), ["basics.label"]);
}

#[test]
fn the_summary_may_be_new_when_what_it_says_is_not() {
    let summary = |text: &str| messages(&engineer(), |copy| copy.basics.summary = Some(text.into()));
    for fine in [
        "Backend engineer with 9 years in payments and logistics, working in Go, Java and PostgreSQL.",
        "Backend engineer who reconciled £1.2bn of freight charges and mentored three engineers.",
    ] {
        assert_eq!(summary(fine), [""; 0]);
    }
    assert_eq!(
        summary("Backend engineer with 10 years in payments and logistics."),
        ["“10” is not in your resume. Keep every number as you wrote it."]
    );
    assert_eq!(
        summary("Backend engineer in payments and logistics, expert in Scala and Go."),
        [not_there("Scala"), "“expert” says more than your resume does.".into()]
    );
    assert_eq!(
        summary("A dynamic team player seeking exciting opportunities to grow in a startup."),
        ["Most of this summary is not in your resume. Use what the resume says."]
    );
}

#[test]
fn a_project_keeps_its_facts_and_may_be_told_in_other_words() {
    let describe = |text: &str| problems(&engineer(), |copy| copy.projects[0].description = Some(text.into()));
    assert_eq!(
        describe("Formatter for plain-text accounting files, open source, 1.4k stars."),
        []
    );
    let message = "“14,000” is not in what you wrote about it. Keep every number as you wrote it.";
    assert_eq!(
        describe("Formatter for plain-text accounting files, open source, 14,000 stars."),
        [("projects.0.description".into(), message.into())]
    );
    assert_eq!(describe("Runs the settlement of a bank.").len(), 1);
}

#[test]
fn no_way_of_writing_hides_a_number_or_a_name() {
    let flow = |rest: &str| {
        reword(
            &engineer(),
            1,
            0,
            &format!("Built the refund and chargeback flow for {rest}."),
        )
    };
    let other = |number: &str| {
        format!("“{number}” is not in what you wrote about this job. Keep every number as you wrote it.")
    };
    assert_eq!(flow("３４０ merchants"), [""; 0]);
    assert_eq!(flow("340 ＂small＂ ＼ merchants"), [""; 0]);
    assert_eq!(flow("９００ merchants"), [other("900")]);
    assert_eq!(flow("٩٠٠ merchants"), [not_there("٩٠٠")]);
    assert_eq!(flow("3\u{200b}400 merchants, in Java"), [other("3400")]);
    assert_eq!(flow("340 merchants, in Fl\u{ad}ink"), [not_there("Flink")]);
}
