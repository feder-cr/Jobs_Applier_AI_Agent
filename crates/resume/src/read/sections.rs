//! A resume's sections by their headings, which may be decorated, spaced out, numbered or in another language.

use super::basics::is_title;
use super::dates::dates;
use crate::document::length;
use crate::pattern::{pattern, patterns};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Summary,
    Work,
    Education,
    Skills,
    Projects,
    Languages,
    Certificates,
    /// Awards, interests, references and the like, which our documents have no place for.
    Other,
}

impl Section {
    /// It holds a list, not a resume's core.
    fn is_extra(self) -> bool {
        matches!(self, Self::Languages | Self::Certificates | Self::Other)
    }
}

static HEADINGS: LazyLock<Vec<(Section, Regex)>> = LazyLock::new(|| {
    [
        (
            Section::Summary,
            r"((professional|career|personal) )?(summary|profile|objective)|(about( me)?|personal statement|profile summary|summary of qualifications)|(perfil( profesional| profissional)?|profil|kurzprofil|zusammenfassung|sobre m[ií]m?|à propos)",
        ),
        (
            Section::Work,
            r"((work|professional|relevant|relevant work|career) )?(experiences?|employment( history)?|work history|career( history)?|internships?)|professional background|((berufs)?erfahrung|(beruflicher )?werdegang|experiencia( laboral| profesional)?|exp[ée]riences?( professionnelles?)?|experi[êe]ncia( profissional)?|esperienza( lavorativa| professionale)?|werkervaring|경력|職歴|経歴|工作经历|工作经验)",
        ),
        (
            Section::Education,
            r"(education( history)?|(academic|educational) (background|qualifications?)|academics|qualifications|education and training)|(ausbildung|bildung|studium|educaci[óo]n|formaci[óo]n( acad[ée]mica)?|formation|[ée]ducation|forma[çc][ãa]o|educa[çc][ãa]o|istruzione|formazione|opleiding|학력|学歴|教育背景|教育经历)",
        ),
        (
            Section::Skills,
            r"((technical|key|core|professional) )?(skills|competencies|expertise|technologies|skill ?set|proficiencies)|tools|(kenntnisse|f[äa]higkeiten|kompetenzen|competencias|habilidades|comp[ée]tences|compet[êe]ncias|competenze|vaardigheden|기술|スキル|技能)",
        ),
        (
            Section::Projects,
            r"((selected|personal|side) )?projects|(projekte|proyectos|projets|projetos|progetti|projecten)",
        ),
        (
            Section::Languages,
            r"(languages|language skills|language proficiency|sprachen|sprachkenntnisse|idiomas|langues|lingue|talen|언어|言語|语言)",
        ),
        (
            Section::Certificates,
            r"(certifications?|certificates|licen[cs]es)|(zertifikate|zertifizierungen|certificados|certificaciones|certificats|certificazioni|certificaten)",
        ),
        (
            Section::Other,
            r"(awards|achievements|honou?rs|volunteer( experience|ing|work)?|interests|hobbies|publications|references|referees|activities|courses|training|extracurricular activities)|(interessen|hobbys|ehrenamt|referenzen|auszeichnungen|publikationen|weiterbildung(en)?)",
        ),
    ]
    .map(|(section, names)| (section, pattern(&format!("(?i)^(?:{names})$"))))
    .into()
});

fn section_named(text: &str) -> Option<Section> {
    HEADINGS
        .iter()
        .find(|(_, names)| names.is_match(text))
        .map(|(section, _)| *section)
}

patterns! {
    /// A list item ("• Languages", "- Skills") is content, even as one word.
    LISTED = r"^[•▪◦·*–-]\s";
    CLOSED = r"[*–—=_#-]$";
    /// "03 / Skills", "2. Experience", "§01 Education", "0 2 E D U C A T I O N": the section's number isn't its name. Not
    /// "10 Experience" or "3 Awards", lines in a list.
    NUMBERED = r"^\s*§?\s*(?:\d{1,2}\s*[/.):–—-]\s*|0 ?\d\s+)";
    DECORATION = r"[^\p{L}\p{N}\s&/]+";
    /// "C H A R T N O T E · S U M M A R Y": what stands between a letter-spaced line's parts.
    BETWEEN_PARTS = r"\s+[·•|—–:]\s+";
    SPACED_OUT = r"^(\S ){3,}\S$";
    STUDY = r"^STUD(Y|IES)$";
    CAPITALS = r"^[\p{Lu} ]+$";
    /// A qualifier keeps its space: "WO R K EX PE R IE NCE" is "WORK EXPERIENCE".
    QUALIFIER = r"^(WORK|PROFESSIONAL|RELEVANT|CAREER|TECHNICAL|KEY|CORE)(\p{Lu})";
    BOTH = r"(?i)\s*(?:&|/|\band\b)\s*";
    SELECTED = r"(?i)\b(selected|recent|featured|client|creative)$";
}

/// Letter-spaced text, even where the PDF's kerning glued a pair back together: "E X P E R I E N C E", "SU M M A RY".
fn is_spaced(text: &str) -> bool {
    let words: Vec<_> = text.split(' ').map(|word| word.chars().count()).collect();
    words.len() >= 4
        && words.iter().all(|word| *word <= 3)
        && words.iter().filter(|word| **word == 1).count() * 2 > words.len()
}

/// A line that is a section heading, and which section: decorated ("— SKILLS —", "■ Education:"), letter-spaced ("E X P E
/// R I E N C E") or two in one ("Skills & Tools", "Education and Certifications": the first names it, unless it is one of
/// the other sections).
pub(super) fn heading_of(line: &str) -> Option<Section> {
    if LISTED.is_match(line) && !CLOSED.is_match(line) {
        return None;
    }
    let unnumbered = NUMBERED.replace(line, "");
    let plain = DECORATION
        .replace_all(&unnumbered, " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let spaced = is_spaced(&plain);
    if spaced && BETWEEN_PARTS.is_match(&unnumbered) {
        // A styled line names its section last: "Clinical history · Experience".
        return BETWEEN_PARTS.split(&unnumbered).filter_map(heading_of).last();
    }
    let text = if spaced || SPACED_OUT.is_match(&plain) {
        plain.replace(' ', "")
    } else {
        plain
    };
    if text.is_empty() || length(&text) > 40 {
        return None;
    }
    // "STUDY", "TOOLKIT": headings only in capitals; "Study" is a project.
    if STUDY.is_match(&text) {
        return Some(Section::Education);
    }
    if text == "TOOLKIT" {
        return Some(Section::Skills);
    }
    let whole = section_named(&text);
    if whole.is_some() || is_title(&text) {
        return whole;
    }
    // Capitals the PDF split apart: "ED UCATION", "E XPE RI E NCE".
    if CAPITALS.is_match(&text) && text.split(' ').count() <= 8 {
        let found = section_named(&QUALIFIER.replace(&text.replace(' ', ""), "$1 $2"));
        if found.is_some() {
            return found;
        }
    }
    // Not "Training & Development" or "Languages & Frameworks": lines in a list. "Honors & Awards", "Licenses and
    // Certifications": both name one.
    let parts: Vec<_> = BOTH.split(&text).map(section_named).collect();
    let first = parts[0].filter(|first| first.is_extra());
    let Some(first) = first else { return parts[0] };
    // "Training & Education": every part a section, the main one names it.
    let named = parts.into_iter().collect::<Option<Vec<_>>>()?;
    Some(named.into_iter().find(|section| !section.is_extra()).unwrap_or(first))
}

/// A section on one line: "Skills: grill, knife skills, stock control".
fn on_one_line(line: &str) -> Option<(Section, &str)> {
    let (name, rest) = line.split_once(": ")?;
    let section = section_named(name.trim())?;
    let is_list = matches!(section, Section::Skills | Section::Languages | Section::Certificates);
    (is_list && !rest.trim().is_empty()).then(|| (section, rest.trim()))
}

/// The text's lines under each heading; `top` is everything before the first.
#[derive(Debug, Default)]
pub(super) struct Sections<'a> {
    pub top: Vec<&'a str>,
    pub summary: Vec<&'a str>,
    pub work: Vec<&'a str>,
    pub education: Vec<&'a str>,
    pub skills: Vec<&'a str>,
    pub projects: Vec<&'a str>,
    pub languages: Vec<&'a str>,
    pub certificates: Vec<&'a str>,
}

/// "Work" alone is also a word in a summary, a project or a skills group: a heading only when it comes after the header,
/// summary or skills, isn't "Selected Work" split over two lines, and two or more date ranges follow it before the next
/// heading, the first within three lines.
fn heads_jobs(lines: &[&str], at: usize, within: Option<Section>) -> bool {
    if !lines[at].eq_ignore_ascii_case("work")
        || !matches!(within, None | Some(Section::Summary | Section::Skills))
        || (at > 0 && SELECTED.is_match(lines[at - 1]))
    {
        return false;
    }
    let under = lines[at + 1..].iter().take_while(|line| heading_of(line).is_none());
    let dated: Vec<_> = under
        .enumerate()
        .filter(|(_, line)| dates(line).is_some())
        .map(|(at, _)| at)
        .collect();
    dated.len() >= 2 && dated[0] < 3
}

pub(super) fn sections_of<'a>(lines: &[&'a str]) -> Sections<'a> {
    let work_has_heading = lines.iter().any(|line| heading_of(line) == Some(Section::Work));
    let mut sections = Sections::default();
    let mut within = None;
    for (at, line) in lines.iter().enumerate() {
        let heading = if !work_has_heading && heads_jobs(lines, at, within) {
            Some(Section::Work)
        } else {
            heading_of(line)
        };
        if heading.is_some() {
            within = heading;
            continue;
        }
        // Under a job or a project it says what was used there, in a summary what they say of themselves, and under
        // "Skills" it is a group of them.
        let is_part = matches!(
            within,
            Some(Section::Summary | Section::Work | Section::Projects | Section::Skills)
        );
        let (within, line) = match on_one_line(line).filter(|_| !is_part) {
            Some((section, rest)) => (Some(section), rest),
            None => (within, *line),
        };
        let under = match within {
            None => &mut sections.top,
            Some(Section::Summary) => &mut sections.summary,
            Some(Section::Work) => &mut sections.work,
            Some(Section::Education) => &mut sections.education,
            Some(Section::Skills) => &mut sections.skills,
            Some(Section::Projects) => &mut sections.projects,
            Some(Section::Languages) => &mut sections.languages,
            Some(Section::Certificates) => &mut sections.certificates,
            Some(Section::Other) => continue,
        };
        under.push(line);
    }
    // No headings it knows: the jobs start at the first line with a range of dates, or the line over it.
    if sections.work.is_empty() && sections.education.is_empty() {
        let first = sections
            .top
            .iter()
            .enumerate()
            .find_map(|(at, line)| dates(line).map(|found| (at, found)));
        if let Some((at, found)) = first {
            let from = if found.before.is_empty() {
                at.saturating_sub(1)
            } else {
                at
            };
            if from > 0 {
                sections.work = sections.top.split_off(from);
            }
        }
    }
    sections
}
