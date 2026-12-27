//! What is drawn, read back out of the file and off the pages.

use crate::Drawing;
use crate::page::Block;
use crate::templates::design;
use chrono::NaiveDate;
use contract::ApiError;
use regex::Regex;
use resume::read::{PdfText, read_resume, read_text};
use resume::samples::{buyer, engineer, nurse, scripts, written};
use resume::{
    Language, Paper, Project, ResumeDocument, ResumeLook, School, Skill, Template, WebProfile, Work, clean_text,
    labels, month, texts,
};
use skrifa::raw::{FontRef, TableProvider, types::Tag};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

const TEMPLATES: [Template; 4] = [
    Template::Classic,
    Template::Modern,
    Template::Compact,
    Template::Timeline,
];

fn look(template: Template) -> ResumeLook {
    ResumeLook {
        template,
        paper: Paper::Letter,
        language: Language::En,
    }
}

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 9, 14).expect("a day")
}

fn draw(person: &ResumeDocument, look: &ResumeLook) -> Drawing {
    Drawing::new(person, look).expect("it can be drawn")
}

fn read(drawing: &Drawing) -> PdfText {
    read_text(drawing.pdf(day())).expect("a whole file")
}

/// Text without its spaces: a line may break anywhere between two words.
fn tight(text: &str) -> String {
    text.split_whitespace().collect()
}

fn text_of(person: &ResumeDocument, template: Template) -> String {
    tight(&read(&draw(person, &look(template))).text)
}

fn on(page: &Block) -> String {
    page.runs().map(|placed| placed.run.text.as_str()).collect()
}

fn highlights(person: &ResumeDocument) -> Vec<&str> {
    let jobs = person.work.iter();
    jobs.flat_map(|job| &job.highlights).map(String::as_str).collect()
}

/// The three people in every template on both papers, and how many pages each may have.
fn all() -> impl Iterator<Item = (String, ResumeDocument, ResumeLook, usize)> {
    let people = [
        (nurse(), Language::En, 1),
        (engineer(), Language::En, 2),
        (buyer(), Language::De, 1),
    ];
    let ways = TEMPLATES.map(|template| [Paper::Letter, Paper::A4].map(|paper| (template, paper)));
    people.into_iter().flat_map(move |(person, language, pages)| {
        ways.into_iter().flatten().map(move |(template, paper)| {
            let look = ResumeLook {
                template,
                paper,
                language,
            };
            (format!("{} {look:?}", person.basics.name), person.clone(), look, pages)
        })
    })
}

#[test]
fn everything_is_there_in_reading_order() {
    for (name, person, look, most_pages) in all() {
        let drawing = draw(&person, &look);
        assert_inside(&drawing, &look);
        let file = drawing.pdf(day());
        assert!(file.len() < 60_000, "{name}: {} bytes", file.len());
        let pdf = hayro_syntax::Pdf::new(file.clone()).expect("a whole file");
        assert_eq!(pdf.pages().len(), drawing.pages.len());
        assert!(pdf.pages().len() <= most_pages, "{name}");
        let size = match look.paper {
            Paper::Letter => (612.0, 792.0),
            Paper::A4 => (595.0, 842.0),
        };
        for page in pdf.pages().iter() {
            let (width, height) = page.render_dimensions();
            assert_eq!((width.round(), height.round()), size, "{name}");
        }

        let text = tight(&read_text(file).expect("a whole file").text);
        let after = |part: &str, from: usize| {
            let found = text[from..].find(&tight(part));
            from + found.unwrap_or_else(|| panic!("{name}: “{part}” is not in {}", &text[from..]))
        };
        // Who it is comes first, where every reader looks.
        let basics = &person.basics;
        for part in [Some(&basics.name), basics.email.as_ref(), basics.phone.as_ref()] {
            assert!(after(part.expect("they have one"), 0) < 300, "{name}");
        }
        // A job is its title, its employer, its dates and its points, one job after the other.
        let mut last = after(labels(look.language).work, 0);
        for job in &person.work {
            let title = after(&job.position, last);
            last = after(&job.name, title).max(after(&month(job.start_date.as_deref(), look.language), title));
            assert!(last - title < 140, "{name}");
            for point in &job.highlights {
                last = after(point, last);
            }
        }
        for (path, value) in texts(&person) {
            if !["Date", "date", "countryCode", "url", "network"]
                .iter()
                .any(|end| path.ends_with(end))
            {
                after(&value, 0);
            }
        }
    }
}

/// `places.txt` has the start of every line as the site has always printed it, of one resume as people write them and of
/// one with long paragraphs, whose lines are chosen together.
#[test]
fn every_line_begins_where_it_always_did() {
    let said = highlights(&engineer()).join(" ");
    let said: Vec<_> = said.split(' ').map(str::to_owned).collect();
    let mut wordy = nurse();
    wordy.work[0].highlights = (0..16).map(|n| said[n * 4..][..20 + 2 * n].join(" ")).collect();
    let group = |n: usize| Skill {
        name: said[n].clone(),
        keywords: said[n * 9..][..40].to_vec(),
    };
    wordy.skills = (0..4).map(group).collect();
    for section in include_str!("tests/places.txt").split("\n\n") {
        let (title, expected) = section.split_once('\n').expect("lines under a title");
        let (who, look) = title.split_once(' ').expect("a person and a look");
        let person = if who == "wordy" { &wordy } else { &engineer() };
        let look = serde_json::from_str(look).expect("a look");
        let mut lines: Vec<(usize, f32, f32, String)> = Vec::new();
        for (page, block) in (1..).zip(&draw(person, &look).pages) {
            for placed in block.runs() {
                let foot = placed.top + placed.ascent;
                match lines.last_mut() {
                    Some((before, _, y, text)) if *before == page && (*y - foot).abs() < 0.3 => {
                        text.push_str(&placed.run.text);
                    }
                    _ => lines.push((page, placed.x, foot, placed.run.text.clone())),
                }
            }
        }
        for (line, (page, x, y, text)) in expected.lines().zip(&lines) {
            let parts: Vec<_> = line.splitn(4, ' ').collect();
            let near = |part: &str, number: f32| part.parse::<f32>().is_ok_and(|there| (there - number).abs() < 0.05);
            let there = parts[0] == page.to_string() && near(parts[1], *x) && near(parts[2], *y);
            assert!(
                there && text.starts_with(parts[3]),
                "{title}: “{text}” is on page {page} at {x} {y}, not {line}"
            );
        }
        assert_eq!(lines.len(), expected.lines().count(), "{title}");
    }
}

/// The nurse with so many points at her first job, which moves everything after them.
fn nurse_with(points: usize) -> ResumeDocument {
    let mut person = nurse();
    let line = |line| format!("Did the thing number {line} well.");
    person.work[0].highlights = (0..points).map(line).collect();
    // A tall one: its heading has room on the page long after it has not.
    person.education[0].institution = "Example State University ".repeat(12);
    person
}

/// `breaks.txt` has what the second page begins with, wherever the first one ends.
#[test]
fn every_page_ends_where_it_always_did() {
    for line in include_str!("tests/breaks.txt").lines() {
        let parts: Vec<_> = line.splitn(3, ' ').collect();
        let template = match parts[0] {
            "classic" => Template::Classic,
            _ => Template::Modern,
        };
        let mut person = nurse_with(parts[1].parse().expect("a number"));
        let said = highlights(&engineer()).join(" ");
        person.skills[1].keywords = said.split(' ').map(str::to_owned).collect();
        let second = on(&draw(&person, &look(template)).pages[1]);
        assert!(second.starts_with(parts[2]), "{line}: {second}");
    }
}

#[test]
fn a_reader_finds_every_field_again() {
    // An address is printed without its scheme.
    let scheme = Regex::new(r"^https?://(www\.)?").expect("a pattern");
    let plain = |document: &ResumeDocument| -> Vec<_> {
        let texts = texts(document).into_iter();
        texts
            .map(|(path, text)| (path, scheme.replace(&text, "").into_owned()))
            .collect()
    };
    for (name, person, look, _) in all() {
        let read = read_resume(draw(&person, &look).pdf(day())).expect("it reads as a resume");
        assert_eq!(plain(&read.document), plain(&person), "{name}");
    }
}

#[test]
fn each_script_is_printed_as_written_or_refused() {
    // With accents that make no letter of their own, which fonts draw in as many ways as there are.
    let accents = written("Adébáyọ̀ Ọlá", "Lagos", &["Кут за́мка й замка́."]);
    for person in scripts().into_iter().chain([accents]) {
        let mut printed = 0;
        for template in TEMPLATES {
            match Drawing::new(&person, &look(template)) {
                Err(refusal) => assert_eq!(refusal.code, "cannot_print"),
                Ok(drawing) => {
                    printed += 1;
                    let text = tight(&clean_text(&read(&drawing).text));
                    for part in [&person.basics.name].into_iter().chain(&person.work[0].highlights) {
                        assert!(text.contains(&tight(part)), "“{part}” is not in {text}");
                    }
                }
            }
        }
        assert!(printed >= 3, "{}", person.basics.name);
    }
}

#[test]
fn a_letter_no_font_has_is_refused_by_name() {
    let mut person = nurse();
    person.basics.name = "Dana 李 Whitlock".into();
    person.work[0].highlights.push("Won “Nurse of the month” 🏆 李".into());
    for template in TEMPLATES {
        let refusal: ApiError = Drawing::new(&person, &look(template)).expect_err("nobody can read it");
        assert_eq!((refusal.status, refusal.code.as_str()), (422, "cannot_print"));
        assert_eq!(
            refusal.message,
            "This template cannot print these characters: 李 🏆. Write them another way or take them out, or use a PDF of \
             your own."
        );
        assert_eq!(refusal.extra.characters, ["李", "🏆"]);
    }
}

#[test]
fn every_letter_the_fonts_have_can_be_printed() {
    for template in TEMPLATES {
        let faces = design(template).faces;
        let printed = |letter: char| faces.iter().all(|face| face.font().has(letter));
        // Some letters are written another way before they are printed, and one only says that accents belong together.
        let letters: BTreeSet<_> = ('!'..=char::MAX)
            .filter(|letter| *letter != '\u{34f}')
            .map(|letter| clean_text(&letter.to_string()))
            .filter(|letter| !letter.is_empty() && letter.chars().all(printed))
            .collect();
        assert!(letters.len() > 600, "{template:?} has {}", letters.len());
        let mut person = nurse();
        for some in letters.into_iter().collect::<Vec<_>>().chunks(300) {
            // An accent needs a letter to stand on, and one that does not become another with it.
            let some: String = some.iter().map(|letter| format!("q{letter} ")).collect();
            person.basics.name.clone_from(&some);
            person.basics.summary = Some(some.clone());
            person.work[0].name.clone_from(&some);
            // One shape for two letters, of which the file can name one.
            let [text, some] = [text_of(&person, template), tight(&some)].map(|text| text.replace('µ', "μ"));
            assert_eq!(text.matches(&some).count(), 3, "{template:?}: {some} is not in {text}");
        }
    }
}

/// Readers take a wide kern for a space, and a joined letter for a strange one.
#[test]
fn the_fonts_have_no_kerning_and_no_joined_letters() {
    let files = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/fonts")).expect("the fonts");
    let paths = files.map(|file| file.expect("a file").path());
    let fonts: Vec<_> = paths
        .filter(|path| path.extension().is_some_and(|end| end == "ttf"))
        .collect();
    assert_eq!(fonts.len(), 9);
    for path in fonts {
        let data = std::fs::read(&path).expect("a file");
        let font = FontRef::new(&data).expect("a font");
        assert!(font.table_data(Tag::new(b"kern")).is_none());
        let joins = font.gsub().ok().and_then(|table| table.feature_list().ok());
        let moves = font.gpos().ok().and_then(|table| table.feature_list().ok());
        for list in [joins, moves].into_iter().flatten() {
            for feature in list.feature_records() {
                let tag = feature.feature_tag().to_string();
                assert!(
                    !["kern", "liga", "clig", "dlig", "calt"].contains(&&*tag),
                    "{tag} in {path:?}"
                );
            }
        }
    }
    let mut person = nurse();
    person.basics.name = "Avo Fifield Tofflé".into();
    assert!(text_of(&person, Template::Classic).starts_with("AvoFifieldTofflé"));
}

#[test]
fn no_page_ends_on_a_heading_or_on_the_head_of_a_job() {
    let heads = Regex::new("(Experience|Education|Skills|Certifications|Languages|Nurse|TX|Present|Apr 2021)$");
    let heads = heads.expect("a pattern");
    let mut ends = BTreeSet::new();
    // One line more each time, so that the page ends once at every line of what comes after the first job.
    for points in 13..=32 {
        let mut person = nurse_with(points);
        // Three lines, too few to part them and too many for the room a heading asks for.
        person.skills[0].keywords = vec!["Wound care on every floor".into(); 9];
        for template in [Template::Classic, Template::Timeline] {
            let text = on(&draw(&person, &look(template)).pages[0]);
            let text = text.trim_end();
            assert!(!heads.is_match(text), "{template:?} with {points}: {text}");
            ends.insert(text.chars().rev().take(12).collect::<String>());
        }
    }
    assert!(ends.len() > 9, "{ends:?}");
}

/// The names of groups beside them are cut at the same line, and stay with their skills.
#[test]
fn two_lines_at_least_of_a_text_stand_on_each_page() {
    let mut cut = 0;
    for points in 1..=30 {
        let mut person = nurse_with(points);
        let keywords = vec!["Wound care and all that comes with it".into(); 24];
        let name = "Of every kind and on all of the floors of the hospital".into();
        person.skills = vec![Skill { name, keywords }; 2];
        for template in TEMPLATES {
            let drawing = draw(&person, &look(template));
            for pages in drawing.pages.windows(2) {
                let [last, first] = [pages[0].texts.last(), pages[1].texts.first()].map(|text| {
                    let runs = &text.expect("no page is empty").runs;
                    let lines: BTreeSet<_> = runs.iter().map(|placed| placed.top.to_bits()).collect();
                    let words: String = runs.iter().map(|placed| placed.run.text.as_str()).collect();
                    (words, lines.len())
                });
                if last.0.contains("Wound") && first.0.contains("Wound") && !first.0.starts_with("Of every") {
                    cut += 1;
                    assert!(
                        last.1 > 1 && first.1 > 1,
                        "{template:?} with {points}: {last:?} {first:?}"
                    );
                }
            }
        }
    }
    assert!(cut > 9, "{cut}");
}

/// Nothing is drawn over the edge of a page or of its text.
fn assert_inside(drawing: &Drawing, look: &ResumeLook) {
    let (beside, above) = design(look.template).margin;
    let (width, height) = drawing.size;
    for placed in drawing.pages.iter().flat_map(Block::runs) {
        // The space a line was broken at has no place on it.
        let space = placed.run.glyphs.last().filter(|_| placed.run.text.ends_with(' '));
        let right = placed.x + placed.run.width() - space.map_or(0.0, |space| space.advance);
        assert!(
            placed.x > beside - 0.1 && right < width - beside + 0.1,
            "{look:?} {placed:?}"
        );
        assert!(
            placed.top > above - 0.1 && placed.top + placed.height < height - above + 0.1,
            "{look:?} {placed:?}"
        );
    }
}

#[test]
fn what_is_taller_than_a_page_goes_on_over_the_next_one() {
    let words = |count| (0..count).map(|at| format!("word{at}")).collect::<Vec<_>>().join(" ");
    let mut person = nurse();
    person.work[1].highlights = vec![words(120); 10];
    let keywords: Vec<_> = (0..60).map(|at| format!("{} skill{at}", words(30))).collect();
    person.skills = vec![Skill {
        name: "Everything".into(),
        keywords,
    }];
    // What describes a project stays on one page wherever there is a page for it.
    let mut other = nurse();
    other.projects = vec![Project {
        name: "Handbook".into(),
        description: Some(words(1200)),
        ..Project::default()
    }];
    for template in TEMPLATES {
        let look = look(template);
        let drawing = draw(&person, &look);
        assert_inside(&drawing, &look);
        let text = tight(&read(&drawing).text);
        assert_eq!(text.matches("word118word119").count(), 10);
        for keyword in &person.skills[0].keywords {
            assert!(text.contains(&tight(keyword)), "{template:?}: {keyword}");
        }
        let drawing = draw(&other, &look);
        assert_inside(&drawing, &look);
        assert!(
            tight(&read(&drawing).text).contains(&tight(&words(1200))),
            "{template:?}"
        );
    }
}

#[test]
fn a_word_wider_than_its_line_is_broken_and_not_cut_off() {
    let mut person = nurse();
    person.basics.summary = Some(format!("{}end", "abcdefghij".repeat(40)));
    // Wider than the margin of the timeline, which has the names of groups.
    person.skills[0].name = "Rechtsanwaltsfachangestellte/Notarfachangestellte".into();
    for template in TEMPLATES {
        let look = look(template);
        let drawing = draw(&person, &look);
        assert_inside(&drawing, &look);
        let text = tight(&read(&drawing).text);
        assert!(text.contains(person.basics.summary.as_deref().unwrap_or_default()));
        assert!(text.contains(&person.skills[0].name));
    }
}

#[test]
fn a_resume_far_too_long_is_refused_before_any_work_is_done() {
    let mut person = engineer();
    person.work[0].highlights = vec!["a".repeat(999); 20];
    person.work = vec![person.work.swap_remove(0); 30];
    let start = Instant::now();
    let refusal = Drawing::new(&person, &look(Template::Classic)).expect_err("nobody reads it");
    assert_eq!((refusal.status, refusal.code.as_str()), (422, "resume_too_long"));
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn an_empty_resume_and_a_half_written_one_are_drawn_too() {
    let position = engineer().work.swap_remove(0).position;
    let work = vec![
        Work {
            position,
            ..Work::default()
        },
        Work::default(),
    ];
    let education = vec![School::default()];
    let half = ResumeDocument {
        work,
        education,
        ..ResumeDocument::default()
    };
    for template in TEMPLATES {
        let empty = draw(&ResumeDocument::default(), &look(template));
        assert_eq!((empty.pages.len(), empty.pdf(day()).is_empty()), (1, false));
        assert_eq!(empty.pictures().len(), 1);
        assert_eq!(text_of(&half, template), "ExperienceSeniorBackendEngineer");
    }
}

#[test]
fn the_same_resume_on_the_same_day_is_the_same_file_and_any_other_is_not() {
    let modern = look(Template::Modern);
    let one = draw(&nurse(), &modern).pdf(day());
    assert!(one == draw(&nurse(), &modern).pdf(day()));
    let paper = Paper::A4;
    assert!(one != draw(&nurse(), &ResumeLook { paper, ..modern }).pdf(day()));
    assert!(one != draw(&nurse(), &modern).pdf(day().succ_opt().expect("a next day")));
}

#[test]
fn links_lead_to_the_web_to_mail_and_to_the_phone_and_nowhere_else() {
    let mut person = engineer();
    person.basics.url = Some("javascript:alert(1)".into());
    let (network, url) = ("Files".into(), "file:///etc/passwd".into());
    person.basics.profiles.push(WebProfile { network, url });
    person.projects[0].url = Some("example.com/über".into());
    let allowed = Regex::new(r"^(https://|mailto:|tel:\+?\d)[!-~]+$").expect("a pattern");
    for template in TEMPLATES {
        let file = draw(&person, &look(template)).pdf(day());
        // As the file has them, not as a careful reader does.
        let pdf = hayro_syntax::Pdf::new(file).expect("a whole file");
        let mut links = Vec::new();
        for page in pdf.pages().iter() {
            use hayro_syntax::object::{Array, Dict, String as Text};
            for note in page
                .raw()
                .get::<Array>("Annots")
                .iter()
                .flat_map(|notes| notes.iter::<Dict>())
            {
                let address = note.get::<Dict>("A").and_then(|action| action.get::<Text>("URI"));
                links.push(String::from_utf8_lossy(address.expect("it leads somewhere").as_bytes()).into_owned());
            }
        }
        for link in [
            "mailto:zofia.wojcik@example.com",
            "https://github.com/example-zofia",
            "https://example.com/%C3%BCber",
        ] {
            assert!(links.iter().any(|there| there == link), "{link} is not in {links:?}");
        }
        assert!(links.iter().all(|link| allowed.is_match(link)), "{links:?}");
    }
}

#[test]
fn what_a_paste_leaves_behind_is_not_printed() {
    let mut person = nurse();
    person.basics.name = "\u{200b}Dana\u{a0} Whit\u{ad}lock\u{feff}".into();
    person.basics.summary = Some("Certi\u{fb01}ed e\u{301}quipe,\n\ttwo\u{2011}way \u{e001}radio".into());
    let text = read(&draw(&person, &look(Template::Classic))).text;
    assert!(text.starts_with("Dana Whitlock\n"), "{text}");
    assert!(text.contains("Certified équipe, two-way radio"), "{text}");
}

/// A site that allows neither scripts nor styles in a page shows them all the same, and nothing is fetched for them.
#[test]
fn a_picture_has_every_letter_and_nothing_a_page_would_refuse() {
    let [element, shape, letter] = [r"<(/?\w+)", r#"<path id="(\w+)""#, r##"<use href="#(\w+)""##]
        .map(|pattern| Regex::new(pattern).expect("a pattern"));
    let attribute = Regex::new(r#" ([\w:-]+)=""#).expect("a pattern");
    let found = |pattern: &Regex, svg: &str| -> Vec<String> {
        pattern.captures_iter(svg).map(|found| found[1].to_owned()).collect()
    };
    for (name, person, look, _) in all() {
        let drawing = draw(&person, &look);
        let pictures = drawing.pictures();
        assert_eq!(pictures.len(), drawing.pages.len());
        for (page, svg) in drawing.pages.iter().zip(&pictures) {
            let elements = ["svg", "path", "defs", "g", "use", "/svg", "/defs", "/g"];
            assert!(
                found(&element, svg).iter().all(|one| elements.contains(&one.as_str())),
                "{name}"
            );
            let attributes = [
                "xmlns",
                "viewBox",
                "role",
                "aria-label",
                "fill",
                "d",
                "id",
                "transform",
                "href",
                "x",
                "y",
            ];
            assert!(
                found(&attribute, svg)
                    .iter()
                    .all(|one| attributes.contains(&one.as_str())),
                "{name}"
            );
            let shapes: BTreeSet<_> = found(&shape, svg).into_iter().collect();
            let letters = found(&letter, svg);
            assert_eq!(letters.len(), tight(&on(page)).chars().count(), "{name}");
            assert_eq!(letters.into_iter().collect::<BTreeSet<_>>(), shapes, "{name}");
            assert_eq!(svg.matches(" href=").count(), svg.matches(r##" href="#"##).count());
        }
    }
}
