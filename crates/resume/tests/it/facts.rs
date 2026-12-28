//! What a resume says about its owner, from its text and its links.

use contract::Suggestions;
use resume::read::{PdfText, facts_of};
use std::time::{Duration, Instant};

fn with_links(lines: &[&str], links: &[&str]) -> Suggestions {
    facts_of(&PdfText {
        text: lines.join("\n"),
        links: links.iter().map(|link| (*link).to_owned()).collect(),
    })
}

fn facts(lines: &[&str]) -> Suggestions {
    with_links(lines, &[])
}

fn name(lines: &[&str]) -> Option<(String, String)> {
    let Suggestions {
        first_name, last_name, ..
    } = facts(lines);
    first_name.zip(last_name)
}

fn named(first: &str, last: &str) -> Option<(String, String)> {
    Some((first.to_owned(), last.to_owned()))
}

#[test]
fn names_in_capitals_with_particles_and_beside_a_title() {
    assert_eq!(name(&["JANE O'NEILL-DOE"]), named("Jane", "O'Neill-Doe"));
    assert_eq!(name(&["Pieter van der Berg"]), named("Pieter", "van der Berg"));
    assert_eq!(name(&["Resume", "Jane Doe | Backend Engineer"]), named("Jane", "Doe"));
    assert_eq!(name(&["Senior Backend Engineer", "Work Experience"]), None);
}

/// The first line that is written like a name can be a heading or a skill.
#[test]
fn a_heading_and_a_skill_are_no_name() {
    assert_eq!(
        name(&["Lebenslauf", "Persönliche Daten", "Name: Pia Beispiel"]),
        named("Pia", "Beispiel")
    );
    assert_eq!(
        name(&["Datos Personales", "Carmen Ejemplo Vela"]),
        named("Carmen Ejemplo", "Vela")
    );
    let linkedin = facts(&[
        "Contact",
        "www.linkedin.com/in/jane-",
        "example-1a2b (LinkedIn)",
        "Top Skills",
        "Design Systems",
        "IV Therapy",
        "Jane Example",
        "Registered Nurse",
        "Columbus, Ohio, United States",
        "Experience",
        "Example Hospital",
        "Registered Nurse",
        "June 2014 - Present (7 years)",
    ]);
    assert_eq!(linkedin.first_name.zip(linkedin.last_name), named("Jane", "Example"));
    assert_eq!(
        linkedin.linkedin.unwrap(),
        "https://www.linkedin.com/in/jane-example-1a2b"
    );
}

#[test]
fn links_behind_words_are_found_and_other_peoples_pages_are_left_alone() {
    let links = [
        "mailto:jane.doe@example.com",
        "https://www.linkedin.com/in/jane-doe-example",
        "https://github.com/jane-doe-example/some-project",
        "https://github.com/jane-doe-example",
        "https://jane-doe.example.com/",
    ];
    let facts = with_links(&["Jane Doe"], &links);
    assert_eq!(facts.email.unwrap(), "jane.doe@example.com");
    assert_eq!(facts.linkedin.unwrap(), "https://www.linkedin.com/in/jane-doe-example");
    assert_eq!(facts.github.unwrap(), "https://github.com/jane-doe-example");
    assert_eq!(facts.website.unwrap(), "https://jane-doe.example.com");
}

#[test]
fn an_address_cut_off_at_the_end_of_its_line_is_not_suggested() {
    let facts = facts(&[
        "Ada Rossi",
        "Berlin | linkedin.com/in/ada-rossi-",
        "example | github.com/ada-rossi-example",
    ]);
    assert_eq!(facts.linkedin, None);
    assert_eq!(facts.github.unwrap(), "https://github.com/ada-rossi-example");
}

#[test]
fn a_period_is_no_phone_number_and_neither_is_one_far_down_the_page() {
    let mut page = vec!["Jane Doe", "2017 - 2020"];
    page.extend(["A line of text"; 20]);
    page.push("Referee: +1 312 555 0147");
    assert_eq!(facts(&page).phone, None);
    assert_eq!(
        facts(&["Jane Doe", "+1 312 555 0147, 2017 - 2020"]).phone.unwrap(),
        "+1 312 555 0147"
    );
}

#[test]
fn titles_come_from_the_lines_with_dates_newest_first_each_once() {
    let page = [
        "Jane Doe",
        "Staff Nurse at Example Clinic",
        "03/2021 – present",
        "Staff Nurse, Example Hospital, 2018 - 2021",
        "- Trained as an engineer on the side, 2016 - 2018",
        "Example School | Teacher | Jan 2012 to Dec 2016",
    ];
    assert_eq!(facts(&page).titles.unwrap(), ["Staff Nurse", "Teacher"]);
}

/// Also in a text that does not read as a tidy resume.
#[test]
fn titles_stand_beside_today_in_every_language_and_can_be_any_trade() {
    for (line, title) in [
        ("Enfermera, marzo 2017 - presente", "Enfermera"),
        ("Contabile | Gennaio 2018 - ad oggi", "Contabile"),
        ("Vendedor | jan 2017 - atual", "Vendedor"),
        ("Dental Hygienist, seit 01/2021", "Dental Hygienist"),
        ("Phlebotomist | 2019 - 2021", "Phlebotomist"),
    ] {
        assert_eq!(facts(&["Jane Doe", line]).titles.unwrap(), [title], "{line}");
    }
    assert_eq!(facts(&["Jane Doe", "Bachelor of Arts, 2013 - 2017"]).titles, None);
}

/// The words of trades stand in streets, addresses and degrees too.
#[test]
fn a_street_an_address_and_a_degree_are_no_title() {
    for line in ["Baker Street 12, London", "Berlin | janedoe.dev"] {
        assert_eq!(facts(&["Jane Doe", line]).titles, None, "{line}");
    }
    let degree = "B.Tech Mechanical Engineering, 2013 - 2017";
    assert_eq!(facts(&["Jane Doe", degree]).titles, None);
    let work = "Line Cook, 2017 - 2019";
    assert_eq!(facts(&["Jane Doe", degree, work]).titles.unwrap(), ["Line Cook"]);
}

#[test]
fn a_line_made_to_be_slow_costs_no_time() {
    for piece in ["a", "a-", "a.", "jan", "2020 ", "+1 ", ".,"] {
        let line = piece.repeat(200_000 / piece.len());
        let many = format!("{}\n", &line[..990]).repeat(200);
        for page in [line.clone(), many, format!("linkedin.com/in/{line}x")] {
            let start = Instant::now();
            with_links(&[&page], &[&format!("mailto:{page}"), &page]);
            assert!(
                start.elapsed() < Duration::from_millis(500),
                "{piece}: {:?}",
                start.elapsed()
            );
        }
    }
}
