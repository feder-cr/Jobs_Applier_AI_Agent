//! The files in `tests/pdf` are of invented people: drawn by the first version of the four templates, as other people's
//! templates look, printed by a browser and written by LibreOffice.

use contract::{ResumeDocument, School, Skill, Spoken, WebProfile, Work};
use resume::read::{PdfText, ReadResume, facts_of, read_lines, read_resume, read_text};
use resume::samples::{buyer, engineer, nurse};
use resume::texts;
use std::time::{Duration, Instant};

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/pdf/{name}.pdf", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn document(name: &str) -> ResumeDocument {
    read_resume(file(name)).unwrap().document
}

fn of_lines(lines: &[&str]) -> ReadResume {
    read_lines(lines.iter().map(|line| (*line).to_owned()))
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn skill(name: &str, keywords: &[&str]) -> Skill {
    Skill {
        name: name.to_owned(),
        keywords: keywords.iter().map(|word| (*word).to_owned()).collect(),
    }
}

fn spoken(language: &str, fluency: &str) -> Spoken {
    Spoken {
        language: language.to_owned(),
        fluency: some(fluency),
    }
}

fn profile(network: &str, url: &str) -> WebProfile {
    WebProfile {
        network: network.to_owned(),
        url: url.to_owned(),
    }
}

/// The first three jobs of the engineer, which the files that look like other people's hold too.
fn jobs() -> Vec<Work> {
    engineer().work.into_iter().take(3).collect()
}

fn document_of(resume: &str) -> ResumeDocument {
    of_lines(&resume.lines().collect::<Vec<_>>()).document
}

/// "Austin TX US".
fn where_lives(document: &ResumeDocument) -> String {
    let location = &document.basics.location;
    let parts = [&location.city, &location.region, &location.country_code];
    parts
        .map(|part| part.as_deref().unwrap_or_default())
        .join(" ")
        .trim()
        .replace("  ", " ")
}

/// Each job's title, employer, and dates.
fn heads(document: &ResumeDocument) -> Vec<[&str; 4]> {
    let mut heads = Vec::new();
    for Work {
        position,
        name,
        start_date,
        end_date,
        ..
    } in &document.work
    {
        let [start, end] = [start_date, end_date].map(|date| date.as_deref().unwrap_or("now"));
        heads.push([position, name, start, end]);
    }
    heads
}

/// The jobs of a resume in lines, one to a line: "Barista | Copper Kettle | 2021-03 - now".
fn jobs_in(resume: &str) -> String {
    let document = read_lines(resume.lines().map(|line| line.trim().to_owned())).document;
    let jobs = heads(&document);
    let jobs = jobs
        .iter()
        .map(|[title, company, start, end]| format!("{title} | {company} | {start} - {end}"));
    jobs.collect::<Vec<_>>().join("\n")
}

#[test]
fn every_field_of_the_four_templates_is_found_again() {
    let files = [
        ("engineer-classic", engineer()),
        ("engineer-compact", engineer()),
        ("engineer-modern", engineer()),
        ("engineer-timeline", engineer()),
        ("nurse-classic", nurse()),
        ("buyer-timeline", buyer()),
    ];
    // An address is printed without its scheme.
    let plain = |document: &ResumeDocument| {
        let short = |text: String| {
            text.trim_start_matches("https://")
                .trim_start_matches("www.")
                .to_owned()
        };
        resume::texts(document)
            .into_iter()
            .map(|(path, text)| (path, short(text)))
            .collect::<Vec<_>>()
    };
    for (name, person) in files {
        assert_eq!(plain(&document(name)), plain(&person), "{name}");
    }
}

#[test]
fn employer_and_place_over_title_and_dates_and_the_points_in_long_lines() {
    let document = document("american");
    assert_eq!(document.work, jobs());
    assert_eq!(document.basics.name, "Zofia Wojcik");
    assert_eq!(document.basics.email, some("zofia@example.com"));
    assert_eq!(document.basics.phone, some("212-555-0143"));
    let profiles = [
        profile("LinkedIn", "https://linkedin.com/in/example-zofia"),
        profile("GitHub", "https://github.com/example-zofia"),
    ];
    assert_eq!(document.basics.profiles, profiles);
    let school = School {
        institution: "Example University".into(),
        study_type: some("Bachelor of Science"),
        area: some("Computer Science"),
        start_date: some("2008-08"),
        end_date: some("2012-05"),
        score: some("3.8"),
    };
    assert_eq!(document.education, [school]);
    let skills = [
        skill(
            "Languages",
            &["Java", "Python", "C/C++", "SQL (Postgres)", "JavaScript"],
        ),
        skill("Developer Tools", &["Git", "Docker", "Google Cloud Platform"]),
    ];
    assert_eq!(document.skills, skills);
}

#[test]
fn a_sidebar_is_read_apart_from_the_column_beside_it() {
    let document = document("sidebar");
    assert_eq!(document.work, jobs());
    assert_eq!(document.basics.name, "Zofia Wojcik");
    assert_eq!(document.basics.label, some("Senior Backend Engineer"));
    assert_eq!(document.basics.email, some("zofia@example.com"));
    assert_eq!(document.basics.phone, some("+44 20 7946 0958"));
    assert_eq!(
        resume::place(&document.basics.location, resume::Language::En),
        "London, UK"
    );
    assert_eq!(document.education[0].institution, "Example University of Krakow");
    assert_eq!(document.education[0].study_type, some("MSc"));
    assert_eq!(document.skills, [skill("", &["Go", "PostgreSQL", "Kafka"])]);
    assert_eq!(
        document.languages,
        [spoken("English", "Fluent"), spoken("Polish", "Native")]
    );
}

#[test]
fn what_a_browser_and_an_office_program_print_is_read() {
    for (name, person) in [("browser", nurse()), ("office", engineer())] {
        let document = document(name);
        assert_eq!(document.work, person.work, "{name}");
        assert_eq!(document.basics.name, person.basics.name);
        assert_eq!(document.basics.email, person.basics.email);
        assert_eq!(document.basics.phone, person.basics.phone);
        // The grade is not on these pages.
        let schools = person
            .education
            .into_iter()
            .map(|school| School { score: None, ..school });
        assert_eq!(document.education, schools.collect::<Vec<_>>(), "{name}");
    }
    let document = document("browser");
    assert_eq!(document.basics.location.city, some("Austin"));
    assert_eq!(document.languages, nurse().languages);
}

#[test]
fn hebrew_and_arabic_come_out_as_they_were_written() {
    let text = read_text(file("right-to-left")).unwrap().text;
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines[0], "יעל כהן (Yael Cohen)");
    assert_eq!(lines[2], "מהנדסת תוכנה (בכירה) בחברת Google מאז 2019");
    // A lam and an alef drawn as one shape.
    assert_eq!(lines[4], "محمد الأحمد (مهندس) 2020 – 2024");
    assert_eq!(lines[5], "Dana Whitlock");
    // On a page that runs from the left, the full stop stands at the right.
    assert_eq!(lines[6], "הדרכתי שלושה מהנדסים.");
}

/// A browser that draws the accent of a letter apart may leave it without a name, in the middle of the word.
#[test]
fn an_accent_without_a_name_does_not_cut_the_word_it_stands_in() {
    let read = read_text(file("raised-accent")).unwrap();
    assert_eq!(read.text, "ΓΙΩΡΓΟΣ ΝΙΚΟΛΑΙ\0ΔΗΣ");
    assert_eq!(facts_of(&read).last_name.unwrap(), "Νικολαιδης");
}

/// LaTeX draws some fonts as pictures without saying which letter each one is, and many files name a font that they do not
/// hold.
#[test]
fn letters_are_read_whatever_their_font_says_of_them() {
    for name in ["bitmap-letters", "font-not-inside"] {
        let text = read_text(file(name)).unwrap().text;
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines[0], "Jane Doe", "{name}");
        assert_eq!(
            lines[1], "jane.doe@example.com | +1 312 555 0123 | linkedin.com/in/jane-doe-example",
            "{name}"
        );
        assert_eq!(
            lines[4], "- Built the booking service that 40 teams use every day.",
            "{name}"
        );
        assert_eq!(lines[8], "Python, Go, Café tooling", "{name}");
    }
}

#[test]
fn linkedins_own_pdf_with_several_titles_at_one_employer() {
    let document = of_lines(&[
        "Contact",
        "jane@example.com",
        "www.linkedin.com/in/jane-example-",
        "1a2b3c (LinkedIn)",
        "Top Skills",
        "Triage",
        "Wound Care",
        "Languages",
        "Spanish (Professional Working Proficiency)",
        "Certifications",
        "Advanced Cardiac Life Support",
        "Jane Example",
        "Charge Nurse at Lakeside Example Hospital",
        "Austin, Texas, United States",
        "Summary",
        "I keep a busy floor calm.",
        "Experience",
        "Lakeside Example Hospital",
        "3 years 2 months",
        "Charge Nurse",
        "March 2021 - Present (1 year 10 months)",
        "Austin, Texas, United States",
        "• Lead a floor of twelve nurses",
        "through nights and weekends.",
        "Page 1 of 2",
        "Staff Nurse",
        "November 2019 - February 2021 (1 year 4 months)",
        "Education",
        "Example State University",
        "Bachelor of Science - BS, Nursing · (2013 - 2017)",
    ])
    .document;
    assert_eq!(document.basics.name, "Jane Example");
    assert_eq!(document.basics.label, some("Charge Nurse at Lakeside Example Hospital"));
    assert_eq!(document.basics.email, some("jane@example.com"));
    assert_eq!(document.basics.summary, some("I keep a busy floor calm."));
    let address = "https://www.linkedin.com/in/jane-example-1a2b3c";
    assert_eq!(document.basics.profiles, [profile("LinkedIn", address)]);
    let employer = "Lakeside Example Hospital";
    let expected = [
        ["Charge Nurse", employer, "2021-03", "now"],
        ["Staff Nurse", employer, "2019-11", "2021-02"],
    ];
    assert_eq!(heads(&document), expected);
    assert_eq!(
        document.work[0].highlights,
        ["Lead a floor of twelve nurses through nights and weekends."]
    );
    assert_eq!(document.education[0].institution, "Example State University");
    assert_eq!(document.education[0].area, some("Nursing"));
    assert_eq!(document.skills, [skill("", &["Triage", "Wound Care"])]);
    assert_eq!(
        document.languages,
        [spoken("Spanish", "Professional Working Proficiency")]
    );
    assert_eq!(document.certificates[0].name, "Advanced Cardiac Life Support");
}

/// It prints its headings and lengths of time in the language of the member, some of them in English.
#[test]
fn linkedins_own_pdf_is_read_in_the_language_of_its_member() {
    let french = "Coordonnées
        www.linkedin.com/in/camille-example (LinkedIn)
        Principales compétences
        Vente
        Languages
        Anglais (Professional Working)
        Camille Exemple
        Responsable de magasin
        Lyon et périphérie
        Expérience
        Maison Verte
        5 ans 4 mois
        Responsable de magasin
        mars 2020 - Present (3 ans)
        Lyon, France
        Vendeuse
        novembre 2017 - février 2020 (2 ans 4 mois)
        Formation
        École Exemple de Commerce
        Commerce · (2015 - 2017)";
    let german = "Kontakt
        www.linkedin.com/in/pia-example (LinkedIn)
        Top-Kenntnisse
        Vertragsrecht
        Pia Beispiel
        Rechtsanwältin
        Hannover, Niedersachsen, Deutschland
        Berufserfahrung
        Lindenberg Versicherung
        Rechtsanwältin
        März 2020 - Present (5 Jahre 10 Monate)
        Hannover, Niedersachsen, Deutschland
        Ausbildung
        Universität Beispielstadt
        Rechtswissenschaft · (2008 - 2014)";
    assert_eq!(
        jobs_in(french),
        "Responsable de magasin | Maison Verte | 2020-03 - now\nVendeuse | Maison Verte | 2017-11 - 2020-02"
    );
    assert_eq!(
        jobs_in(german),
        "Rechtsanwältin | Lindenberg Versicherung | 2020-03 - now"
    );
}

#[test]
fn a_link_that_wraps_at_a_hyphen_is_read_whole() {
    let document = document("wrapped-link");
    let profiles = [
        profile("LinkedIn", "https://linkedin.com/in/example-zofia-wojcik"),
        profile("GitHub", "https://github.com/example-zofia"),
    ];
    assert_eq!(document.basics.profiles, profiles);
    assert_eq!(document.projects[0].name, "Ledger Tools");
    assert_eq!(document.projects[0].url, some("https://example.com/tools/ledger-fmt"));
}

#[test]
fn what_follows_a_link_that_ends_in_a_hyphen_is_not_taken_into_it() {
    let document = of_lines(&[
        "Jane Example",
        "linkedin.com/in/jane-example-",
        "jane@example.com",
        "github.com/jane-",
        "experience",
        "Nurse, Lakeside Example Hospital",
        "May 2021 – Present",
    ])
    .document;
    let profiles = [
        profile("LinkedIn", "https://linkedin.com/in/jane-example-"),
        profile("GitHub", "https://github.com/jane-"),
    ];
    assert_eq!(document.basics.profiles, profiles);
    assert_eq!(document.basics.email, some("jane@example.com"));
    assert_eq!(document.work.len(), 1);
}

#[test]
fn a_german_resume_with_its_own_headings_and_dates() {
    let document = of_lines(&[
        "Lebenslauf",
        "Name: Jörg Süßmayr",
        "E-Mail: joerg@example.com",
        "Telefon: +49 30 23125 014",
        "Berufserfahrung",
        "04/2019 – heute | Einkaufsleiter",
        "Beispiel Feinkost GmbH, Köln",
        "• Führung eines Teams von sechs Einkäufern",
        "09/2013 – 03/2019 | Einkäufer",
        "Musterhof Großhandel AG, Düsseldorf",
        "Sprachen",
        "Deutsch (Muttersprache), Englisch (C1)",
    ])
    .document;
    assert_eq!(document.basics.name, "Jörg Süßmayr");
    assert_eq!(document.basics.email, some("joerg@example.com"));
    assert_eq!(document.basics.phone, some("+49 30 23125 014"));
    let expected = [
        ["Einkaufsleiter", "Beispiel Feinkost GmbH", "2019-04", "now"],
        ["Einkäufer", "Musterhof Großhandel AG", "2013-09", "2019-03"],
    ];
    assert_eq!(heads(&document), expected);
    assert_eq!(
        document.languages,
        [spoken("Deutsch", "Muttersprache"), spoken("Englisch", "C1")]
    );
}

#[test]
fn names_titles_employers_and_schools_are_guesses_and_what_has_a_form_of_its_own_is_not() {
    let unsure = of_lines(&[
        "Dana Whitlock",
        "dana@example.com",
        "Experience",
        "Registered Nurse, Lakeside Example Hospital",
        "May 2021 – Present",
        "• Triage up to 40 patients a shift.",
        "Education",
        "BSc Nursing, Example State University, 2018",
    ])
    .unsure;
    let expected = [
        "basics.name",
        "work.0.name",
        "work.0.position",
        "education.0.institution",
        "education.0.studyType",
        "education.0.area",
    ];
    assert_eq!(unsure, expected);
}

/// A company could not open it, whatever can still be read in it.
#[test]
fn a_file_whose_end_never_arrived_is_refused() {
    for name in ["american", "browser", "engineer-classic", "office", "sidebar"] {
        let whole = file(name);
        for part in [30, 60, 90, 99] {
            assert_eq!(
                read_text(whole[..whole.len() * part / 100].into()),
                None,
                "{name}, {part} %"
            );
        }
        assert!(
            read_text([whole, b"\n<!-- sent by a mail program -->\n".into()].concat()).is_some(),
            "{name}"
        );
    }
}

#[test]
fn what_is_no_resume_is_none_and_nothing_panics() {
    for bytes in ["", "not a pdf", "%PDF-1.7\n%%EOF"] {
        assert_eq!(read_resume(bytes.into()), None);
        assert_eq!(read_text(bytes.into()), None);
    }
    assert_eq!(document("two-lines").basics.email, some("jane@example.com"));
    // Cut off anywhere, it is read or it is not.
    let whole = file("browser");
    for part in 1..50 {
        read_resume(whole[..whole.len() * part / 50].to_vec());
    }
    assert_eq!(read_resume(file("blank")), None);
    assert_eq!(read_text(file("blank")).map(|read| read.text), some(""));
    assert_eq!(of_lines(&[]).document, ResumeDocument::default());
}

/// Trades have other titles than offices, and each language its own.
#[test]
fn a_title_is_told_from_an_employer_in_every_trade_and_language() {
    for (over, title, employer) in [
        ("Experience", "Line Cook", "The Copper Ladle"),
        ("Experience", "Warehouse Worker", "Harbor Freightways"),
        ("Berufserfahrung", "Busfahrer", "Stadtwerke Musterstadt"),
        (
            "Expérience professionnelle",
            "Conseillère clientèle",
            "Banque des Deux Rives",
        ),
        ("Experiencia laboral", "Auxiliar administrativa", "Gestoría Los Olivos"),
        ("Experiência profissional", "Técnico de enfermagem", "Clínica Boa Vista"),
        ("Esperienza lavorativa", "Magazziniere", "Mobili Verdi"),
        ("Werkervaring", "Magazijnmedewerker", "Bakkerij De Molen"),
    ] {
        let expected = vec![[title, employer, "2021-09", "now"]];
        let point = "- Tasks of every day.";
        let name = "Robin Beispiel";
        let stacked = of_lines(&[name, over, title, employer, "09/2021 - present", point]).document;
        assert_eq!(heads(&stacked), expected, "{title} over {employer}");
        let barred = format!("{title} | {employer} | 09/2021 - present");
        assert_eq!(
            heads(&of_lines(&[name, over, &barred, point]).document),
            expected,
            "{barred}"
        );
        let swapped = format!("{employer} | {title} | 09/2021 - present");
        assert_eq!(
            heads(&of_lines(&[name, over, &swapped, point]).document),
            expected,
            "{swapped}"
        );
    }
}

/// The headings of the lists of `matching`, so that a trade which someone adds there is read here as well.
#[test]
fn every_kind_of_work_is_a_title_in_every_usual_layout() {
    let layouts = [
        "{title}\n{company}, Dallas, TX\n03/2019 - present",
        "{title}\n{company}\n03/2019 - present",
        "{company}\n{title}\n03/2019 - present",
        "{title} 03/2019 - present\n{company}, Dallas, TX",
        "{company}, Dallas, TX 03/2019 - present\n{title}",
        "{title}, {company}\n03/2019 - present",
        "{title} at {company}\n03/2019 - present",
        "{title} | {company} | 03/2019 - present",
        "03/2019 - present\n{title}\n{company}",
    ];
    let lists = std::fs::read_dir(format!("{}/../matching/src/words/work", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let lists: String = lists
        .map(|list| std::fs::read_to_string(list.unwrap().path()).unwrap())
        .collect();
    let kinds: Vec<_> = lists
        .lines()
        .filter(|line| line.starts_with(char::is_lowercase))
        .collect();
    assert!(kinds.len() > 200, "the lists have another form now");
    let mut lost = Vec::new();
    for kind in kinds {
        let words = kind.split(' ').map(|word| word[..1].to_uppercase() + &word[1..]);
        let title = words.collect::<Vec<_>>().join(" ");
        for layout in layouts {
            // A company that the reader knows for one, and one that it does not.
            for company in ["Fernhill Partners", "The Copper Ladle"] {
                let job = layout.replace("{title}", &title).replace("{company}", company);
                let read = jobs_in(&format!("Robin Beispiel\nExperience\n{job}\n- Tasks of every day."));
                if read != format!("{title} | {company} | 2019-03 - now") {
                    lost.push(format!("{layout:?}: {read}"));
                }
            }
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// "Fernhill Animal Care" could be a title too: its town says that it is none, or the order of the other job.
#[test]
fn a_company_can_have_the_name_of_a_trade_in_its_own() {
    let with_its_town = "Robin Beispiel
        Experience
        Veterinarian
        Fernhill Animal Care, Dallas, TX
        March 2019 - Present";
    assert_eq!(
        jobs_in(with_its_town),
        "Veterinarian | Fernhill Animal Care | 2019-03 - now"
    );
    let over_its_title = "Robin Beispiel
        Experience
        Fernhill Animal Care
        Veterinarian
        March 2019 - Present
        The Copper Ladle
        Line Cook
        March 2016 - February 2019";
    assert_eq!(
        jobs_in(over_its_title),
        "Veterinarian | Fernhill Animal Care | 2019-03 - now\nLine Cook | The Copper Ladle | 2016-03 - 2019-02"
    );
}

/// The title on a line of its own, and the company with its place beside the dates.
#[test]
fn a_company_can_stand_with_its_place_beside_the_dates() {
    for (company, name) in [
        ("Copper Kettle Coffee, Portland, OR", "Copper Kettle Coffee"),
        ("Harborlight Inc, Austin, TX", "Harborlight Inc"),
        ("Fennel & Co, London", "Fennel & Co"),
        ("Oakline, Manchester", "Oakline"),
        ("Oakline", "Oakline"),
    ] {
        let read = of_lines(&[
            "Robin Beispiel",
            "Experience",
            "Barista",
            &format!("{company} | 2022 - Present"),
            "• Made 300 drinks a day and trained five new people.",
            "Registered Nurse, Emergency Department",
            &format!("{company} | 2020 - 2022"),
            "• Cared for up to 40 patients a shift.",
        ]);
        let expected = [
            ["Barista", name, "2022", "now"],
            ["Registered Nurse, Emergency Department", name, "2020", "2022"],
        ];
        assert_eq!(heads(&read.document), expected, "{company}");
        let points = read.document.work.iter().map(|work| work.highlights.len());
        assert_eq!(points.collect::<Vec<_>>(), [1, 1], "{company}");
    }
}

/// "Chicago" beside the dates is no company when the line above names one.
#[test]
fn a_town_beside_the_dates_is_the_company_only_when_no_other_is_named() {
    let read = |first: &str, second: &str, town: &str| {
        let lines = [
            "Robin Beispiel",
            "Experience",
            first,
            &format!("March 2020 to today, {town}"),
            "• Planned 400 truck routes a day.",
            second,
            "June 2016 to February 2020, Milwaukee",
            "• Wrote the ordering pages of 90 shops.",
        ];
        let document = of_lines(&lines).document;
        let said = heads(&document)
            .into_iter()
            .map(|[title, company, ..]| [title, company].map(String::from));
        said.collect::<Vec<_>>()
    };
    assert_eq!(
        read(
            "Backend engineer, Marlin Freight",
            "Software engineer, Brightwater Tools",
            "Chicago"
        ),
        [
            ["Backend engineer", "Marlin Freight"],
            ["Software engineer", "Brightwater Tools"]
        ]
    );
    // A team behind the title, and a name that is no city's.
    for title in ["Project Manager, Facilities", "Software Engineer, Payments"] {
        assert_eq!(
            read(title, "Office Manager", "Oakridge"),
            [[title, "Oakridge"], ["Office Manager", "Milwaukee"]]
        );
    }
}

/// Schools with what was earned there, one to a line: "Example University | BSc | Biology | 2014 - 2017".
fn schools_in(education: &str) -> String {
    let resume = format!("Robin Beispiel\nEducation\n{education}");
    let document = read_lines(resume.lines().map(|line| line.trim().to_owned())).document;
    let schools = document.education.iter().map(|school| {
        let said = |one: &Option<String>| one.clone().unwrap_or_else(|| "?".to_owned());
        let School {
            study_type,
            area,
            start_date,
            end_date,
            ..
        } = school;
        let [degree, field, start, end] = [study_type, area, start_date, end_date].map(said);
        format!("{} | {degree} | {field} | {start} - {end}", school.institution)
    });
    schools.collect::<Vec<_>>().join("\n")
}

#[test]
fn what_was_studied_is_told_from_the_school_its_town_and_its_dates() {
    let cases = [
        // The town behind the school is no subject.
        (
            "BSc Computer Science\nUniversity of Harlow, Leeds\n2014 - 2017",
            "University of Harlow | BSc | Computer Science | 2014 - 2017",
        ),
        (
            "Bachelor of Commerce\nUniversity of Harlow, Mumbai, India\n2014 - 2017",
            "University of Harlow | Bachelor of Commerce | ? | 2014 - 2017",
        ),
        (
            "University of Harlow, Leeds 2014 - 2017\nBSc Computer Science",
            "University of Harlow | BSc | Computer Science | 2014 - 2017",
        ),
        (
            "Harlow University, Biology, 2014 - 2017",
            "Harlow University | ? | Biology | 2014 - 2017",
        ),
        (
            "University of California, Berkeley\nB.A. Economics, Aug 2011 - May 2015",
            "University of California, Berkeley | B.A. | Economics | 2011-08 - 2015-05",
        ),
        // The month they graduated in.
        (
            "Harlow University\nBachelor of Science in Biology May 2019",
            "Harlow University | Bachelor of Science | Biology | ? - 2019-05",
        ),
        (
            "Harlow University\nBachelor of Science in Biology | May 2019",
            "Harlow University | Bachelor of Science | Biology | ? - 2019-05",
        ),
        (
            "Harlow University\nB.S. Biology, Expected May 2026",
            "Harlow University | B.S. | Biology | ? - 2026-05",
        ),
        (
            "Harlow University May 2019\nB.S. in Biology",
            "Harlow University | B.S. | Biology | ? - 2019-05",
        ),
        (
            "Harlow University\nB.S. in Biology\nMay 2019",
            "Harlow University | B.S. | Biology | ? - 2019-05",
        ),
        // A dash between the two.
        (
            "Harlow University — BA History, 2012 – 2016",
            "Harlow University | BA | History | 2012 - 2016",
        ),
        (
            "BA History — Harlow University, 2012 – 2016",
            "Harlow University | BA | History | 2012 - 2016",
        ),
        (
            "Harlow University - Northfield, 2012 – 2016\nBA History",
            "Harlow University - Northfield | BA | History | 2012 - 2016",
        ),
        // How well it went.
        (
            "University of Harlow, 2011 – 2014\nBSc (Hons) Accounting, 2:1",
            "University of Harlow | BSc (Hons) | Accounting | 2011 - 2014",
        ),
        (
            "Class XII, Harlow Public School, 2014 – 92%",
            "Harlow Public School | ? | Class XII | ? - 2014",
        ),
        // No school of its own.
        (
            "High School Diploma\nHarlow High School\n2011 - 2015",
            "Harlow High School | High School Diploma | ? | 2011 - 2015",
        ),
        ("High School Diploma, 2015", "High School Diploma | ? | ? | ? - 2015"),
        (
            "Harlow University, 1985–92\nBA History",
            "Harlow University | BA | History | 1985 - 1992",
        ),
        // Without the school's own degree in the way of it, nor it in the way of another's.
        (
            "BA History, University of Tulsa, 2014\nHigh School Diploma, 2010",
            "University of Tulsa | BA | History | ? - 2014\nHigh School Diploma | ? | ? | ? - 2010",
        ),
        (
            "University of Tulsa, 2014\nHigh School Diploma, 2010",
            "University of Tulsa | ? | ? | ? - 2014\nHigh School Diploma | ? | ? | ? - 2010",
        ),
        (
            "University of Tulsa, 2014\nHigh School Diploma, Jenks High, 2010",
            "University of Tulsa | ? | ? | ? - 2014\nJenks High | High School Diploma | ? | ? - 2010",
        ),
        // A dash between the degree and its subject.
        (
            "Bachelor of Science – Mathematics and Statistics | University of Leeds | 2012 – 2016",
            "University of Leeds | Bachelor of Science | Mathematics and Statistics | 2012 - 2016",
        ),
        (
            "B.Sc. – Informatik, Universität Hamburg, 2012 – 2016",
            "Universität Hamburg | B.Sc. | Informatik | 2012 - 2016",
        ),
        (
            "Bachelor of Technology - Computer Science and Engineering, Anna University, 2012 – 2016",
            "Anna University | Bachelor of Technology | Computer Science and Engineering | 2012 - 2016",
        ),
        (
            "Anna University, 2012 – 2016\nBA (Hons) - Fine Art",
            "Anna University | BA (Hons) | Fine Art | 2012 - 2016",
        ),
        // Dates over each school.
        (
            "2013 – 2015\nMaster of Education\nHarlow University\n2009 – 2013\nBachelor of Arts in English\nLakeshore College",
            "Harlow University | Master of Education | ? | 2013 - 2015\nLakeshore College | Bachelor of Arts | English | 2009 - 2013",
        ),
        (
            "2013 – 2015\nHarlow University\nMaster of Education\n2009 – 2013\nLakeshore College\nBachelor of Arts in English",
            "Harlow University | Master of Education | ? | 2013 - 2015\nLakeshore College | Bachelor of Arts | English | 2009 - 2013",
        ),
    ];
    let wrong = cases.iter().filter_map(|(written, right)| {
        let read = schools_in(written);
        (read != *right).then(|| format!("{written}\n  read  {read}\n  right {right}"))
    });
    let wrong: Vec<_> = wrong.collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The title under a company is that job's, though the next company stands right under it.
#[test]
fn a_title_under_its_company_is_not_taken_for_the_next_one() {
    let lines = [
        "Robin Beispiel",
        "Experience",
        "Acme 2019 - 2021",
        "Senior Accountant",
        "Beta Corp 2017 - 2019",
        "Accountant",
    ];
    let expected = [
        ["Senior Accountant", "Acme", "2019", "2021"],
        ["Accountant", "Beta Corp", "2017", "2019"],
    ];
    assert_eq!(heads(&of_lines(&lines).document), expected);
}

#[test]
fn the_job_they_have_now_is_known_by_every_word_for_today_and_since() {
    for range in [
        "03/2021 - Present",
        "March 2021 to the present",
        "March 2021 to date",
        "Mar 2021 till now",
        "Mar '21 – Current",
        "Since March 2021",
        "03/2021 –",
        "03/2021 bis heute",
        "März 2021 – jetzt",
        "03.2021 – laufend",
        "seit 03/2021",
        "Seit März 2021",
        "mars 2021 – présent",
        "De mars 2021 à aujourd’hui",
        "mars 2021 - à ce jour",
        "mars 2021 jusqu'à maintenant",
        "mars 2021 – en cours",
        "Depuis mars 2021",
        "marzo 2021 - presente",
        "marzo de 2021 – actualidad",
        "marzo de 2021 a la actualidad",
        "marzo 2021 - Actualmente",
        "marzo 2021 – actual",
        "marzo de 2021 hasta la fecha",
        "Desde marzo de 2021",
        "mar 2021 - atual",
        "mar. 2021 – Atualmente",
        "março de 2021 até o momento",
        "março 2021 - até hoje",
        "03/2021 – em andamento",
        "Desde março de 2021",
        "Marzo 2021 – ad oggi",
        "Da marzo 2021 a oggi",
        "03/2021 – attuale",
        "Marzo 2021 - in corso",
        "Dal 03/2021",
        "maart 2021 – heden",
        "maart 2021 tot nu",
        "mrt 2021 t/m heden",
        "Sinds maart 2021",
        "Mar-2021 to Till Date",
        "mar/2021 - atual",
    ] {
        let read = jobs_in(&format!(
            "Robin Beispiel\nExperience\nLine Cook\nThe Copper Ladle\n{range}\n- Grill."
        ));
        assert_eq!(read, "Line Cook | The Copper Ladle | 2021-03 - now", "{range}");
    }
}

#[test]
fn a_time_that_is_over_is_known_however_it_is_written() {
    for (range, time) in [
        ("March 15th, 2019 to June 20th, 2021", "2019-03 - 2021-06"),
        ("15.03.2019 bis 20.06.2021", "2019-03 - 2021-06"),
        ("Du 1er mars 2019 au 30 juin 2021", "2019-03 - 2021-06"),
        ("marzo de 2019 a junio de 2021", "2019-03 - 2021-06"),
        ("de março de 2019 até junho de 2021", "2019-03 - 2021-06"),
        ("Da marzo 2019 a giugno 2021", "2019-03 - 2021-06"),
        ("maart 2019 tot en met juni 2021", "2019-03 - 2021-06"),
        ("03/2019 a 06/2021", "2019-03 - 2021-06"),
        ("Mar '19 – Jun '21", "2019-03 - 2021-06"),
        ("03/19 – 06/21", "2019-03 - 2021-06"),
        ("Mar '98 – Jun '01", "1998-03 - 2001-06"),
        ("2019–21", "2019 - 2021"),
        ("[2019 - 2021]", "2019 - 2021"),
        ("Period: 03/2019 - 06/2021", "2019-03 - 2021-06"),
        ("March – June 2019", "2019-03 - 2019-06"),
        ("Mar-19 to Jun-21", "2019-03 - 2021-06"),
        ("mar/2019 - jun/2021", "2019-03 - 2021-06"),
        ("Fall 2019 – Spring 2021", "2019 - 2021"),
        ("Q1 2019 – Q2 2021", "2019 - 2021"),
    ] {
        let read = jobs_in(&format!(
            "Robin Beispiel\nExperience\nLine Cook\nThe Copper Ladle\n{range}\n- Grill."
        ));
        assert_eq!(read, format!("Line Cook | The Copper Ladle | {time}"), "{range}");
    }
    let seasons = "Robin Beispiel
        Experience
        Barista, Copper Kettle (2019)
        Lifeguard | Example Pool | Summer 2018";
    assert_eq!(
        jobs_in(seasons),
        "Barista | Copper Kettle | 2019 - 2019\nLifeguard | Example Pool | 2018 - 2018"
    );
}

#[test]
fn dates_in_a_sentence_about_the_work_are_no_job() {
    let resume = "Robin Beispiel
        Experience
        Line Cook
        The Copper Ladle
        2018 - present
        Led the move to a new kitchen from March 2020 to May 2021.
        Trained all new cooks for the summer of 2019 - 2020";
    assert_eq!(jobs_in(resume), "Line Cook | The Copper Ladle | 2018 - now");
}

/// The heading stands under the education, so that the jobs are lost when it is not known.
#[test]
fn jobs_stand_under_many_headings_and_not_under_every_kind_of_experience() {
    let under = |heading: &str| {
        jobs_in(&format!(
            "Robin Beispiel\nEducation\nBSc Nutrition, Example University\n2012 - 2016\n{heading}\nLine Cook\nThe Copper Ladle\n2019 - 2021"
        ))
    };
    for heading in [
        "Clinical Experience",
        "Restaurant & Bar Experience",
        "Experience in Kitchens",
        "Career History",
        "Berufspraxis",
        "Beruflicher Werdegang",
        "Praktische Erfahrungen",
        "Parcours professionnel",
        "Expériences professionnelles",
        "Expérience hôtelière",
        "Trayectoria profesional",
        "Historial laboral",
        "Experiências Profissionais",
        "Percurso profissional",
        "Esperienze professionali",
        "Esperienze di lavoro",
        "Relevante werkervaring",
        "Loopbaan",
    ] {
        assert_eq!(
            under(heading),
            "Line Cook | The Copper Ladle | 2019 - 2021",
            "{heading}"
        );
    }
    for heading in [
        "User Experience",
        "Volunteer Experience",
        "Volunteering Experience",
        "Educational Experience",
        "10 years of experience",
    ] {
        assert_eq!(under(heading), "", "{heading}");
    }
}

/// Each layout with two jobs, because the second one says how the first is to be read.
#[test]
fn title_company_and_dates_are_told_apart_in_the_layouts_people_use() {
    let two_jobs =
        "Dental Hygienist | Bright Smile Dental | 2021-03 - now\nReceptionist | Hotel Marlowe Gate | 2018-05 - 2021-02";
    for layout in [
        // The company first, its dates at the edge, the title under it.
        "Bright Smile Dental 03/2021 - Present
        Dental Hygienist
        - Cleaned teeth.
        Hotel Marlowe Gate 05/2018 - 02/2021
        Receptionist
        - Kept the books.",
        // The company with its town and the title in one line, as in the templates of Google.
        "Bright Smile Dental, Leeds — Dental Hygienist
        MARCH 2021 - PRESENT
        Cleaned teeth.
        Hotel Marlowe Gate, York — Receptionist
        MAY 2018 - FEBRUARY 2021
        Kept the books.",
        // The dates in a column of their own, and the town under them.
        "03/2021 - Present
        Leeds, UK
        Dental Hygienist, Bright Smile Dental
        - Cleaned teeth.
        05/2018 - 02/2021
        York, UK
        Receptionist, Hotel Marlowe Gate
        - Kept the books.",
        // That column is narrow, and its lines break.
        "03/2021 –
        Present
        Dental Hygienist
        Bright Smile Dental
        - Cleaned teeth.
        05/2018
        – 02/2021
        Receptionist
        Hotel Marlowe Gate
        - Kept the books.",
        // The new form of Europass: the title in capitals and the company in one line.
        "01/03/2021 – CURRENT Leeds, United Kingdom
        DENTAL HYGIENIST Bright Smile Dental
        - Cleaned teeth.
        15/05/2018 – 28/02/2021 York, United Kingdom
        RECEPTIONIST Hotel Marlowe Gate
        - Kept the books.",
        // How they worked, behind the title or the company.
        "Dental Hygienist (part-time)
        Bright Smile Dental, Leeds
        03/2021 - Present
        Receptionist
        Hotel Marlowe Gate · Full-time
        05/2018 - 02/2021",
        "Dental Hygienist at Bright Smile Dental (03/2021 - Present)
        - Cleaned teeth.
        Receptionist at Hotel Marlowe Gate (05/2018 - 02/2021)
        - Kept the books.",
        "Company: Bright Smile Dental
        Position: Dental Hygienist
        Duration: 03/2021 - Present
        Cleaned teeth.
        Company: Hotel Marlowe Gate
        Position: Receptionist
        Duration: 05/2018 - 02/2021
        Kept the books.",
    ] {
        let read = jobs_in(&format!("Robin Beispiel\nExperience\n{layout}"));
        // The day of the first of March could be the third of January: then only the year is sure.
        let read = read.replace("| 2021 - now", "| 2021-03 - now");
        assert_eq!(read.to_lowercase(), two_jobs.to_lowercase(), "{layout}");
    }
}

/// Many write only the first word with a capital, some words begin with a small letter, and "HR" has the form of a state.
#[test]
fn a_title_is_known_however_it_is_written() {
    for title in [
        "Lead developer",
        "Embedded software engineer",
        "Unskilled worker",
        "Health and safety officer",
        "iOS Developer",
        "eCommerce Manager",
        "Manager, HR",
        "Registered Nurse, OR",
        "Praktikum in der Buchhaltung",
        "Marketing - Internship",
    ] {
        for layout in [
            "{title}\nLakeside Example Hospital\n03/2019 - present",
            "Lakeside Example Hospital, Dallas, TX\n{title}\n03/2019 - present",
            "{title} 03/2019 - present\nLakeside Example Hospital",
        ] {
            let job = layout.replace("{title}", title);
            let read = jobs_in(&format!("Robin Beispiel\nExperience\n{job}\n- Tasks of every day."));
            assert_eq!(
                read,
                format!("{title} | Lakeside Example Hospital | 2019-03 - now"),
                "{layout}"
            );
        }
    }
}

#[test]
fn a_company_can_have_any_name() {
    for company in [
        "ladle.com",
        "eLadle",
        "Ladle!",
        "Smith Bros.",
        "Finch and Harbor plc",
        "Comercial Ejemplo S.A. de C.V.",
        "ab-drogerie markt GmbH + Co. KG",
        "Zahnarztpraxis Dr. med. Beispiel",
        "Volksbank Beispielhausen eG",
        "Self-employed",
    ] {
        for layout in [
            "Line Cook\n{company}\n03/2019 - present",
            "Line Cook\n{company} | 03/2019 - present",
            "Line Cook 03/2019 - present\n{company}",
        ] {
            let job = layout.replace("{company}", company);
            let read = jobs_in(&format!("Robin Beispiel\nExperience\n{job}\n- Tasks of every day."));
            assert_eq!(read, format!("Line Cook | {company} | 2019-03 - now"), "{layout}");
        }
    }
    let in_small_letters = "Robin Beispiel\nExperience\nLine Cook\nSucrerie nationale du Nord\n03/2019 - present";
    assert_eq!(
        jobs_in(in_small_letters),
        "Line Cook | Sucrerie nationale du Nord | 2019-03 - now"
    );
}

#[test]
fn a_town_behind_a_company_is_no_part_of_its_name() {
    for (company, place) in [
        ("The Copper Ladle, 83022 Rosenheim", "83022 Rosenheim"),
        ("The Copper Ladle - Austin, TX", "Austin, TX"),
        ("The Copper Ladle, Lyon (69)", "Lyon (69)"),
        ("The Copper Ladle – Curitiba/PR", "Curitiba/PR"),
    ] {
        let work = of_lines(&["Experience", "Line Cook", company, "03/2019 - present"])
            .document
            .work;
        assert_eq!(work[0].name, "The Copper Ladle");
        assert_eq!(work[0].location, some(place));
    }
    assert_eq!(
        jobs_in("Robin Beispiel\nExperience\nKellnerin bei der Stadt Beispielhausen\nseit 03/2019"),
        "Kellnerin | Stadt Beispielhausen | 2019-03 - now"
    );
}

/// What is wrong here ends up in an application, so a company that nobody can read is left for the person to fill in.
#[test]
fn no_job_gets_the_company_or_the_dates_of_another_one() {
    let with_a_break = "Robin Beispiel
        Experience
        Barista
        Copper Kettle
        01/2022 - Present
        - Coffee.
        Career break
        01/2021 - 12/2021
        Waiter
        Marlow's Diner
        01/2018 - 12/2020
        - Tables.";
    assert_eq!(
        jobs_in(with_a_break),
        "Barista | Copper Kettle | 2022-01 - now\nCareer break |  | 2021-01 - 2021-12\nWaiter | Marlow's Diner | 2018-01 - 2020-12"
    );
    let on_their_own = "Robin Beispiel
        Experience
        Acme Corp
        Senior Designer
        03/2020 - Present
        - Drew.
        Designer
        01/2018 - 02/2020
        - Drew.
        Freelance Photographer
        01/2015 - 12/2017
        - Took pictures.";
    assert_eq!(
        jobs_in(on_their_own),
        "Senior Designer | Acme Corp | 2020-03 - now\nDesigner | Acme Corp | 2018-01 - 2020-02\nFreelance Photographer |  | 2015-01 - 2017-12"
    );
    let under_a_name_no_rule_knows = "Robin Beispiel
        Experience
        Marlowe Bus Lines
        Driver
        02/2020 - Present
        - Drove.
        Sucrerie nationale du Nord
        Line Cook
        01/2017 - 01/2020
        - Cooked.";
    let read = jobs_in(under_a_name_no_rule_knows);
    assert!(
        read.starts_with("Driver | Marlowe Bus Lines | 2020-02 - now\nLine Cook | "),
        "{read}"
    );
    assert_eq!(read.matches("Marlowe").count(), 1, "{read}");
}

/// "Telemetry" is no company, least of all under a hospital. Without a company over it, "Line Cook, Oakline" has one.
#[test]
fn a_branch_behind_a_title_is_no_company() {
    let nurse = "Robin Beispiel
        Experience
        Lakeside Example Hospital, Dallas, TX
        Registered Nurse, ICU 06/2021 - Present
        - Cared.
        Registered Nurse, Telemetry 05/2019 - 05/2021
        - Cared.";
    assert_eq!(
        jobs_in(nurse),
        "Registered Nurse, ICU | Lakeside Example Hospital | 2021-06 - now\nRegistered Nurse, Telemetry | Lakeside Example Hospital | 2019-05 - 2021-05"
    );
    let cook = "Robin Beispiel\nExperience\nLine Cook, Oakline\n03/2019 - present";
    assert_eq!(jobs_in(cook), "Line Cook | Oakline | 2019-03 - now");
}

#[test]
fn a_prize_a_task_and_a_project_under_a_job_are_none() {
    for line in [
        "Voted Best Barista (2019)",
        "Top Sales Manager in the Region (2019)",
        "- Team lead for six people since 2020",
        "- Seit 2020 stellvertretender Schichtleiter",
        "- New till system (Jan 2020 – Mar 2021)",
    ] {
        let resume = format!("Robin Beispiel\nExperience\nBarista\nCopper Kettle\n2018 - present\n- Coffee.\n{line}");
        assert_eq!(jobs_in(&resume), "Barista | Copper Kettle | 2018 - now", "{line}");
    }
    let listed = "Robin Beispiel
        Experience
        - Line Cook, The Copper Ladle, since 2019
        - Waiter, Marlow's Diner, 2017 - 2019";
    assert_eq!(
        jobs_in(listed),
        "Line Cook | The Copper Ladle | 2019 - now\nWaiter | Marlow's Diner | 2017 - 2019"
    );
}

/// The first form of Europass prints the names of the fields on the left, some of them on two lines.
#[test]
fn what_a_form_prints_before_a_value_is_no_part_of_it() {
    let italian = "FORMATO EUROPEO PER IL CURRICULUM VITAE
        INFORMAZIONI PERSONALI
        Nome Giulia Beispiel
        ESPERIENZA LAVORATIVA
        • Date (da – a) Gennaio 2018 – presente
        • Nome e indirizzo del datore di
        lavoro
        Studio Contabile Rinaldi, Firenze
        • Tipo di azienda o settore Servizi alle imprese
        • Tipo di impiego Contabile
        • Principali mansioni e responsabilità Bilanci e buste paga
        • Date (da – a) Settembre 2014 – Dicembre 2017
        • Nome e indirizzo del datore di lavoro Hotel Belvedere, Siena
        • Tipo di impiego Receptionist";
    let read =
        "Contabile | Studio Contabile Rinaldi | 2018-01 - now\nReceptionist | Hotel Belvedere | 2014-09 - 2017-12";
    assert_eq!(jobs_in(italian), read);
    let document = read_lines(italian.lines().map(|line| line.trim().to_owned())).document;
    assert_eq!(document.basics.name, "Giulia Beispiel");
    assert_eq!(document.work[0].highlights, ["Bilanci e buste paga"]);
}

#[test]
fn one_company_can_stand_over_several_titles() {
    for over in [
        "Oakmont Outfitters, Omaha, NE",
        "Oakmont Outfitters, Omaha, NE 2018 – Present",
    ] {
        let resume = format!(
            "Robin Beispiel
            Experience
            {over}
            Store Manager 04/2021 – Present
            - Leads 22 people.
            Sales Associate 02/2018 – 03/2021
            - Sold shoes.
            Brightside Shoes, Lincoln, NE
            Cashier 06/2015 – 01/2018"
        );
        let read = "Store Manager | Oakmont Outfitters | 2021-04 - now
            Sales Associate | Oakmont Outfitters | 2018-02 - 2021-03
            Cashier | Brightside Shoes | 2015-06 - 2018-01";
        let read: Vec<_> = read.lines().map(str::trim).collect();
        assert_eq!(jobs_in(&resume), read.join("\n"), "{over}");
    }
}

#[test]
fn a_list_of_skills_can_be_called_by_what_a_trade_works_with() {
    for heading in [
        "TECHNIQUES",
        "Laboratory techniques",
        "KIT AND SOFTWARE",
        "Tools & Equipment",
        "Machines, tools and software",
        "Outils et logiciels",
        "Werkzeuge und Maschinen",
        "Geräte / Software",
        "Techniken",
        "Herramientas y programas",
        "TÉCNICAS",
        "Equipamentos e software",
        "Strumenti e software",
        "Tecniche",
        "Apparatuur en software",
    ] {
        let resume = format!("Robin Beispiel\nEducation\nExample University, 2016\n{heading}\nPhase One, Lightroom");
        let skills = document_of(&resume).skills;
        let keywords: Vec<_> = skills.iter().flat_map(|group| &group.keywords).collect();
        assert_eq!(keywords, ["Phase One", "Lightroom"], "{heading}");
    }
    // Under a job they are what was used there, and the next one is still a job.
    for heading in [
        "Tools and equipment",
        "Laboratory techniques:",
        "Software Tools",
        "Outils",
    ] {
        let resume = format!(
            "Robin Beispiel\nExperience\nWelder, Example Metal, 2019 - 2021\n- Welded frames.\n{heading}\n- Angle grinder\n\
             Fitter, Example Works, 2015 - 2019\n- Fitted pipes."
        );
        let document = document_of(&resume);
        let titles: Vec<_> = document.work.iter().map(|job| &*job.position).collect();
        assert_eq!(titles, ["Welder", "Fitter"], "{heading}");
    }
    // One of them alone is a group in a list, or a line of a job.
    let resume = "Robin Beispiel\nExperience\nLine Cook, The Copper Ladle, 2019 - 2021\nEquipment\n- Ovens.";
    assert!(document_of(resume).skills.is_empty());
}

#[test]
fn what_else_there_is_to_say_is_no_skill() {
    for heading in [
        "OTROS DATOS",
        "Otros datos de interés",
        "Información adicional",
        "ADDITIONAL INFORMATION",
        "Other information",
        "Miscellaneous",
        "Sonstiges",
        "Weitere Angaben",
        "Informations complémentaires",
        "Divers",
        "Outras informações",
        "Informações adicionais",
        "Altre informazioni",
        "Overige gegevens",
        "Aanvullende informatie",
    ] {
        let resume =
            format!("Robin Beispiel\nSkills\nExcel, SAP\n{heading}\nCar and time, shifts\nLanguages: German, Spanish");
        let document = document_of(&resume);
        let keywords: Vec<_> = document.skills.iter().flat_map(|group| &group.keywords).collect();
        assert_eq!(keywords, ["Excel", "SAP"], "{heading}");
        assert_eq!(document.languages.len(), 2, "{heading}");
    }
    // Skills that are named there are some.
    for line in [
        "Technical Skills: Python, Tableau",
        "- Computer: Python, Tableau",
        "- EDV: Python, Tableau",
        "Proficient in Python, Tableau",
    ] {
        let work = "Experience\nAnalyst, Example Bank, 2019 - 2021\n- Built models.";
        let document = document_of(&format!(
            "Robin Beispiel\n{work}\nAdditional information\n{line}\nOwn car"
        ));
        let keywords: Vec<_> = document.skills.iter().flat_map(|group| &group.keywords).collect();
        assert_eq!(keywords, ["Python", "Tableau"], "{line}");
        assert_eq!(document.work[0].highlights, ["Built models."]);
    }
}

/// On a line of a job it is more often who it was for.
#[test]
fn a_company_can_stand_before_its_province() {
    let resume = "Robin Beispiel\nExperience\nBaker\nMaple Foods, Ontario\n2019 - 2021\n- Baked bread.";
    let document = document_of(resume);
    assert_eq!(heads(&document), [["Baker", "Maple Foods", "2019", "2021"]]);
}

/// The code of the post stands before the town or behind it, and says nothing of either.
#[test]
fn a_town_is_read_with_its_postal_code() {
    for (place, read) in [
        ("Dallas, Texas 75201", "Dallas TX US"),
        ("Austin, TX 78701-1234", "Austin TX US"),
        ("12 Main Street, Austin, Texas", "Austin TX US"),
        ("1200 Main Street, Austin, TX 78701", "Austin TX US"),
        // What has a number as long is no town.
        ("P.O. Box 1234, Boise, ID 83701", "Boise ID US"),
        ("Apartment 1204, Boise, Idaho 83701", "Boise ID US"),
        ("P.O. Box 12345, Nairobi, Kenya", "Nairobi KE"),
        // Nor is what stands before the town.
        ("One Main Street, Austin, TX 78701", "Austin TX US"),
        ("4500 Oak, Dallas, Texas 75201", "Dallas TX US"),
        ("12 Sunset Blvd Los Angeles, CA 90028", "Los Angeles CA US"),
        ("12 Sunset Blvd St. Louis MO 63101", "St. Louis MO US"),
        ("Lindenhof, 04107 Leipzig", "Leipzig"),
        ("Rose Cottage, Little Whitwell, York YO1 7HH", "York GB"),
        ("Toronto, ON M5V 2T6", "Toronto ON CA"),
        ("Toronto, Ontario M5V 2T6", "Toronto ON CA"),
        ("Vancouver, BC V6B 1A1, Canada", "Vancouver BC CA"),
        ("Montréal, Québec", "Montréal QC CA"),
        ("04107 Leipzig", "Leipzig"),
        ("04107 Leipzig, Germany", "Leipzig DE"),
        ("Domstraße 4 | 50667 Köln", "Köln"),
        ("Lindenweg 4, 60311 Frankfurt am Main", "Frankfurt am Main"),
        ("75011 Paris", "Paris"),
        ("8001 Zürich, Switzerland", "Zürich CH"),
        // Two letters behind the town are no state where the code comes first.
        ("20121 Milano MI", "Milano"),
        ("04107 Leipzig, DE", "Leipzig DE"),
        // Some codes are only from one country.
        ("3511 AB Utrecht", "Utrecht NL"),
        ("1012 AB Amsterdam NL", "Amsterdam NL"),
        ("London SW1A 1AA", "London GB"),
        ("Bunbury WA 6230", "Bunbury WA AU"),
        ("Recife, PE, 50010-000", "Recife PE BR"),
        ("1000-001 Lisboa", "Lisboa PT"),
        ("Mumbai, Maharashtra, India - 400001", "Mumbai Maharashtra IN"),
        ("Noida, Uttar Pradesh 201301", "Noida Uttar Pradesh"),
        ("12 Mill Lane, London SW1A 1AA, UK", "London GB"),
        ("560001 Bengaluru", "Bengaluru"),
        ("12 Lake Road, Bengaluru, Karnataka 560001", "Bengaluru Karnataka"),
        ("Bengaluru - 560001, Karnataka, India", "Bengaluru Karnataka IN"),
        ("Sydney, NSW 2000, Australia", "Sydney NSW AU"),
    ] {
        for line in [
            place.to_owned(),
            format!("{place} | robin@example.com | (312) 555-0123"),
        ] {
            let read_there = of_lines(&["Robin Beispiel", &line, "Experience"]);
            assert_eq!(where_lives(&read_there.document), read, "{line}");
        }
    }
    for line in [
        "Nursing License 123456",
        "2021 Graduate",
        "12345 Elm Drive",
        "ISO 27001",
    ] {
        assert_eq!(where_lives(&of_lines(&["Robin Beispiel", line]).document), "", "{line}");
    }
    // Nor is one with many digits the number of a phone, and a phone with as many is no code.
    for (line, phone) in [
        ("Austin, TX 78701-1234 | (312) 555-0123", "(312) 555-0123"),
        ("Telefon: 04101-1234", "04101-1234"),
        ("Hamburg | 04101-1234 | robin@example.com", "04101-1234"),
    ] {
        let read_there = of_lines(&["Robin Beispiel", line, "Experience"]).document;
        assert_eq!(read_there.basics.phone, some(phone), "{line}");
    }
}

#[test]
fn a_town_is_read_behind_its_label_and_without_its_comma() {
    for (line, read) in [
        ("Location: Austin, TX", "Austin TX US"),
        ("Location: Berlin", "Berlin"),
        ("Address: 12 Mill Lane, Leeds LS1 4AB", "Leeds GB"),
        ("Current location: Austin, TX or remote", "Austin TX US"),
        ("Location: Remote, US", "US"),
        ("Woonplaats: Utrecht", "Utrecht"),
        ("Dirección: Zaragoza, España", "Zaragoza ES"),
        ("Wohnort: Leipzig", "Leipzig"),
        ("Adresse : 12 rue de l'Exemple, 69003 Lyon", "Lyon"),
        ("Cidade: São Paulo", "São Paulo"),
        ("Città: Torino", "Torino"),
        (
            "Email: robin@example.com | Location: Austin, TX | Phone: (312) 555-0123",
            "Austin TX US",
        ),
        ("Location: Berlin   Phone: +49 30 5550123", "Berlin"),
        ("Email address: robin@example.com | Location: Berlin", "Berlin"),
        ("Based in Berlin, Germany", "Berlin DE"),
        ("Product designer based in Rio de Janeiro, Brazil", "Rio de Janeiro BR"),
        ("Based in London. Available from May.", "London"),
        ("Based in the Netherlands", "NL"),
        ("robin@example.com | Based in Berlin", "Berlin"),
        ("Boston MA  (312) 555-0123", "Boston MA US"),
        ("Tampa Florida", "Tampa FL US"),
        ("Tampa Florida  813 555 0166  robin@example.com", "Tampa FL US"),
        ("Austin TX", "Austin TX US"),
        ("Charleston West Virginia", "Charleston WV US"),
        ("Berlin Germany", "Berlin DE"),
        ("Toronto Ontario Canada", "Toronto ON CA"),
        // No towns, or not said well enough.
        ("Location: Remote", ""),
        ("Location: Open to relocation", ""),
        ("Location: Flexible", ""),
        ("Preferred location: Berlin", ""),
        ("Nationality India", ""),
        ("Marketing Germany", ""),
        ("Human Resources IN", ""),
        ("Address: Baker Street", ""),
        ("Fort Washington", ""),
        ("Country Manager Germany", ""),
        ("Data Science MS", ""),
        ("Baker at a small company based in Berlin", ""),
    ] {
        let document = of_lines(&["Robin Beispiel", line, "Experience"]).document;
        assert_eq!(where_lives(&document), read, "{line}");
        assert_eq!(document.basics.name, "Robin Beispiel");
    }
    // An accountant is not in California for it, and nobody is in the country of their name.
    for lines in [
        &["Robin Beispiel CA robin@example.com", "Experience"][..],
        &["Robin Beispiel", "Robin Beispiel CA", "Experience"],
        &["Curriculum Vitae", "Robin Holland  robin@example.com", "Experience"],
    ] {
        assert_eq!(of_lines(lines).document.basics.location.country_code, None, "{lines:?}");
    }
    // What is sure goes before what can be something else.
    for line in [
        "Key Account Germany",
        "Preferred location: Berlin",
        "Assistant to a director based in Berlin",
        "Berlin Germany",
    ] {
        let read_there = of_lines(&["Robin Beispiel", line, "Austin, TX", "Experience"]).document;
        assert_eq!(where_lives(&read_there), "Austin TX US", "{line}");
    }
    // And what stands beside it on the line is still read.
    let nurse = of_lines(&[
        "Robin Beispiel",
        "Location: Austin, TX | Registered Nurse",
        "Experience",
    ])
    .document;
    assert_eq!(nurse.basics.label, some("Registered Nurse"));
    let document = of_lines(&["CURRÍCULUM VÍTAE", "Nombre: Robin Beispiel", "Dirección: Zaragoza"]).document;
    assert_eq!(
        (&*document.basics.name, &*where_lives(&document)),
        ("Robin Beispiel", "Zaragoza")
    );
}

/// Beside or under the rest they have a heading of their own, and in a table no colon.
#[test]
fn who_it_is_about_can_stand_under_a_heading_too() {
    let document = of_lines(&[
        "Lebenslauf",
        "Persönliche Daten",
        "Name Robin Beispiel",
        "E-Mail robin@example.com",
        "Berufserfahrung",
        "Fliesenleger",
        "Bad & Boden Petersen, Göttingen",
        "08/2015 – 03/2019",
        "Ausbildung",
        "Realschule Musterstadt",
        "2005 – 2011",
        "Kontakt",
        "Beispielweg 4, 37073 Göttingen",
    ])
    .document;
    assert_eq!(document.basics.name, "Robin Beispiel");
    assert_eq!(document.basics.location.city, some("Göttingen"));
    assert_eq!(
        heads(&document),
        [["Fliesenleger", "Bad & Boden Petersen", "2015-08", "2019-03"]]
    );
}

#[test]
fn dots_stand_between_what_and_where() {
    let document = of_lines(&[
        "Annelie Beispiel",
        "Product Designer · Berlin, Germany",
        "annelie@example.com",
        "Experience",
        "Papierkran · Product Designer",
        "Mar 2022 – Present · Berlin",
        "- Own the design of the invoices.",
        "UX Designer · Lichtung Studio",
        "Sep 2019 – Feb 2022 · Hamburg",
    ])
    .document;
    let expected = [
        ["Product Designer", "Papierkran", "2022-03", "now"],
        ["UX Designer", "Lichtung Studio", "2019-09", "2022-02"],
    ];
    assert_eq!(heads(&document), expected);
    assert_eq!(document.work[0].location, some("Berlin"));
    assert_eq!(document.basics.label, some("Product Designer"));
    let location = &document.basics.location;
    assert_eq!((&location.city, &location.country_code), (&some("Berlin"), &some("DE")));
}

#[test]
fn a_country_is_known_by_the_name_its_people_give_it() {
    for (place, country) in [
        ("Sevilla, España", "ES"),
        ("São Paulo, Brasil", "BR"),
        ("Torino, Italia", "IT"),
        ("Utrecht, Nederland", "NL"),
        ("Genève, Suisse", "CH"),
        ("Kraków, Polska", "PL"),
    ] {
        let document = of_lines(&["Robin Beispiel", place, "robin@example.com"]).document;
        assert_eq!(document.basics.location.country_code, some(country), "{place}");
    }
}

#[test]
fn what_stands_behind_a_town_is_no_part_of_it() {
    for line in [
        "London SE15 / robin@example.com",
        "robin@example.com | London SW1A 1AA",
        "London, UK (open to remote)",
    ] {
        let document = of_lines(&["Robin Beispiel", line]).document;
        assert_eq!(document.basics.location.city, some("London"), "{line}");
    }
}

#[test]
fn jobs_can_have_numbers_and_places_beside_their_dates() {
    let document = of_lines(&[
        "Robin Beispiel",
        "Work Experience",
        "1. Site Engineer",
        "Orange City Constructions",
        "July 2022 - Present",
        "* Checked the concrete of two towers.",
        "2. Junior Engineer",
        "Riverside Builders Ltd.",
        "August 2020 - June 2022",
        "* Drew the layout.",
    ])
    .document;
    let expected = [
        ["Site Engineer", "Orange City Constructions", "2022-07", "now"],
        ["Junior Engineer", "Riverside Builders Ltd.", "2020-08", "2022-06"],
    ];
    assert_eq!(heads(&document), expected);
    let document = of_lines(&[
        "Robin Beispiel",
        "Experience",
        "Medical Assistant, Cedar Hollow Clinic",
        "August 2021 – Present, Austin, TX",
        "- Take vital signs.",
    ])
    .document;
    assert_eq!(
        heads(&document),
        [["Medical Assistant", "Cedar Hollow Clinic", "2021-08", "now"]]
    );
    assert_eq!(document.work[0].location, some("Austin, TX"));
}

#[test]
fn skills_can_stand_behind_their_heading_or_under_tools() {
    let above = ["Robin Beispiel", "Qualifications", "Level 2 Food Hygiene"];
    let behind = of_lines(&[&above[..], &["Skills: knife skills, grill, stock control"]].concat());
    let under = of_lines(&[&above[..], &["Tools", "knife skills, grill, stock control"]].concat());
    let expected = [skill("", &["knife skills", "grill", "stock control"])];
    assert_eq!(behind.document.skills, expected);
    assert_eq!(under.document.skills, expected);
}

#[test]
fn a_languages_list_that_ends_in_a_comma_leaves_no_empty_skill() {
    let document = of_lines(&["Languages", "Deutsch (Muttersprache),", "Englisch (C1)"]).document;
    assert_eq!(
        document.languages,
        [spoken("Deutsch", "Muttersprache"), spoken("Englisch", "C1")]
    );
    assert_eq!(document.skills, []);
}

/// Pieces of invented resumes and what is read in them, right or not: a change to one rule shows here what else it changes.
/// Write it down anew only after a look at each piece. "?" marks what is a guess.
#[test]
fn every_piece_is_read_as_it_always_was() {
    for piece in include_str!("pieces.txt").trim_end().split("\n\n") {
        let (lines, before) = piece.split_once("\n=\n").unwrap();
        let ReadResume { document, unsure } = read_lines(lines.lines().map(str::to_owned));
        let facts = facts_of(&PdfText {
            text: lines.to_owned(),
            links: Vec::new(),
        });
        let guess = |path: &String| if unsure.contains(path) { "?" } else { "" };
        let read = texts(&document).into_iter().chain(texts(&facts));
        let read: Vec<_> = read
            .map(|(path, text)| format!("{path}{}: {text}", guess(&path)))
            .collect();
        assert_eq!(read, before.lines().collect::<Vec<_>>(), "{lines}");
    }
}

#[test]
fn no_text_is_too_strange_to_fit_the_contract_and_none_takes_long_to_read() {
    let pieces = [
        "A",
        "1 ",
        "((",
        "•",
        " | ",
        "a@a.",
        "x.y.",
        "http://a.a.",
        "Jan 2020 – ",
        "Berlin, ",
        "– ",
        "GPA 3.",
    ];
    let headings = [
        "Experience",
        "Education",
        "Skills",
        "Projects",
        "Certifications",
        "Languages",
        "Summary",
    ];
    for piece in pieces {
        let long = piece.repeat(1000 / piece.len());
        let short = piece.repeat(5);
        let mut lines = vec!["Dana Whitlock"];
        for heading in headings {
            lines.extend([heading, &long, "x", &long]);
            lines.extend([&*short; 300]);
        }
        let start = Instant::now();
        let document = of_lines(&lines).document;
        assert!(
            start.elapsed() < Duration::from_millis(2500),
            "{piece}: {:?}",
            start.elapsed()
        );
        contract::read::<ResumeDocument>(serde_json::to_value(document).unwrap()).unwrap();
    }
}
