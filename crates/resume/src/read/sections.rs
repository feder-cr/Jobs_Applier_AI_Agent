//! A resume's sections by their headings, which may be decorated, spaced out, numbered or in another language.

use super::basics::is_title;
use super::dates::{dates, from_then_on};
use crate::document::length;
use crate::pattern::{pattern, patterns};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    /// Who they are and how to reach them, which most resumes print over all headings.
    Person,
    Summary,
    Work,
    Education,
    Skills,
    /// The tools and methods of a trade. They are skills, but under a job they are what was used there.
    Kit,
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

/// What a trade works with. One of them alone is often a word in a list, and two are a heading: "KIT AND SOFTWARE".
const KIT: &str = "(kit|tools|equipment|instruments|machines|machinery|software|hardware|techniques|matériel|outils|logiciels|geräte|maschinen|werkzeuge|equipos?|herramientas|programas|equipamentos?|ferramentas|attrezzature|strumenti|programmi|apparatuur|gereedschap|programma( ?s)?)";

static HEADINGS: LazyLock<Vec<(Section, Regex)>> = LazyLock::new(|| {
    [
        (
            Section::Person,
            r"contact( me| details| info(rmation)?)?|personal (details|info(rmation)?|data)|kontakt(daten)?|(persönliche|personen) ?(daten|angaben)|zur person|(informations|données) personnelles|coordonnées|(datos|información) (personal(es)?|de contacto)|contacto|(dados|informações) pessoais|contatos?|(dati|informazioni) personali|contatti|recapiti|(persoonlijke|contact) ?gegevens",
        ),
        (
            Section::Summary,
            r"((professional|career|personal|executive) )?(summary|profile|objective)|(about( me)?|personal statement|profile summary|summary of qualifications)|(perfil( profesional| profissional)?|profil( professionnel)?|kurzprofil|über mich|zusammenfassung|extracto|resumen( profesional)?|resumo( profissional)?|sobre m[ií]m?|à propos( de moi)?|profilo( professionale| personale)?|sommario|riepilogo|chi sono|profiel|samenvatting|over mij)",
        ),
        (
            Section::Work,
            r"((work|professional|relevant|relevant work|career) )?(experiences?|employment( history)?|work history|career( history)?|internships?)|professional background|(berufliche |praktische |relevante )?(berufs|arbeits|praxis)?erfahrung(en)?|berufspraxis|(berufliche[rs]? )?(werdegang|stationen|laufbahn|tätigkeiten|hintergrund)|berufstätigkeit|praktika|(exp[ée]riences?|parcours|historique|emplois)( professionnel(le)?s?| de travail| pro)?|(experiencias?|trayectoria|historial|vida|historia)( laboral(es)?| profesional(es)?| de trabajo)|experiencias?|(experi[êe]ncias?|percurso|hist[óo]rico|trajet[óo]ria|atua[çc][ãa]o)( profissional| profissionais| laboral| de trabalho)|experi[êe]ncias?|(esperienz[ae]|percorso|storia)( lavorativ[ae]| professional[ei]| di lavoro)|esperienz[ae]|((relevante )?werk|beroeps)?ervaring(en)?|(arbeids|werk)verleden|loopbaan|(경력|職歴|経歴|工作经历|工作经验)",
        ),
        (
            Section::Education,
            r"(education( history)?|(academic|educational) (background|qualifications?)|educational experience|academics|qualifications|education and training)|((schul|hochschul|akademische |schulische )?(aus)?bildung|bildungsweg|(akademischer|schulischer) werdegang|aus und weiterbildung|studium|(educaci[óo]n|formaci[óo]n|estudios)( acad[ée]mic[ao]s?| universitari[ao]s?| reglada| realizados)?|(formations?|[ée]ducation|études|dipl[ôo]mes?|cursus|scolarité)( acad[ée]miques?| universitaires?| scolaires?| initiale| obtenus)?|parcours (scolaire|universitaire|acad[ée]mique)|(forma[çc][ãa]o|educa[çc][ãa]o|habilita[çc][õo]es)( acad[êeé]micas?| escolar| superior| liter[áa]rias)?|escolaridade|(istruzione|formazione|studi)( scolastica| accademica| universitaria)?|titoli di studio|opleiding(en)?|onderwijs|scholing|학력|学歴|教育背景|教育经历)",
        ),
        (
            Section::Skills,
            r"((technical|key|core|professional|top) )?(skills|competencies|expertise|technologies|skill ?set|proficiencies)|((software|computer|it) )?skills|((fach|sprach|edv|it|top|computer|besondere|weitere)?[ -]?kenntnisse|f[äa]higkeiten|(kern)?kompetenzen|stärken|(principales )?(comp[ée]tences|aptitudes)( techniques| clés| professionnelles| informatiques| principales)?|(savoir-faire|atouts|logiciels)|(competencias|habilidades|conocimientos)( t[ée]cnic[ao]s| clave| profesionales| inform[áa]ticos)?|(principais )?(compet[êe]ncias|conhecimentos)( t[ée]cnic[ao]s| principais| profissionais)?|(competenze|capacità|conoscenze)( tecniche| principali| professionali| digitali| informatiche| personali)?|(belangrijkste |computer)?vaardigheden|competenties|kennis|기술|スキル|技能)",
        ),
        (
            Section::Kit,
            r"(lab(oratory)? )?techniques|tools|{KIT}(( (and|&|und|et|y|e|en) | ?/ ?| ){KIT})+|outils|herramientas|ferramentas|strumenti|werkzeuge|gereedschap(pen)?|techniken|technieken|tecniche|t[ée]cnicas",
        ),
        (
            Section::Projects,
            r"((selected|personal|side) )?projects|(projekte|proyectos|projets|projetos|progetti|projecten)",
        ),
        (
            Section::Languages,
            r"(languages|language skills|language proficiency|(fremd)?sprachen|sprachkenntnisse|idiomas|l[ií]nguas|langues( étrangères)?|lingue( straniere)?|conoscenze linguistiche|talen(kennis)?|언어|言語|语言)",
        ),
        (
            Section::Certificates,
            r"(certifications?|certificates|licen[cs]es)|(zertifikate|zertifizierungen|certificados|certificaciones|certifica[çc][õo]es|certificats|certificazioni|certificaten)",
        ),
        (
            Section::Other,
            r"(awards|achievements|honou?rs|volunteer(ing)?( experience| ?work)?|voluntary (experience|work)|interests|hobbies|publications|references|referees|activities|courses|training|extracurricular activities|(additional|other|further) (information|details)|miscellaneous)|((sonstige|weitere) (angaben|informationen)|sonstiges|(autres )?informations (complémentaires|supplémentaires|diverses)|divers|(otros|más) datos( de inter[ée]s)?|(datos|informaci[óo]n) adicional(es)?|otra informaci[óo]n|(outr[ao]s|mais) (informações|dados)|(informações|dados) (adicionais|complementares)|(altre|ulteriori) informazioni|informazioni aggiuntive|(overige|aanvullende) (gegevens|informatie)|overig)|(interessen|hobbys|ehrenamt|referenzen|auszeichnungen|publikationen|(fort|weiter)bildung(en)?|centres d.int[ée]r[êe]t|loisirs|bénévolat|r[ée]f[ée]rences|intereses|aficiones|voluntariado|referencias|cursos|interesses|interessi|volontariato|referenze|corsi|vrijwilligerswerk|referenties|cursussen)",
        ),
    ]
    .map(|(section, names)| (section, pattern(&format!("(?i)^(?:{})$", names.replace("{KIT}", KIT)))))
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
    BOTH = r"(?i)\s*(?:&|/)\s*|\s+(?:and|und|et|y|e|en)\s+";
    KIND_OF_EXPERIENCE = r"(?i)^(\P{L}*([\p{L}&]+ ){1,4}(experiences?|(berufs)?erfahrung(en)?|ervaring)|(experiences?|exp[ée]riences?|experi[êe]n?cias?|esperienz[ae]|erfahrung(en)?|ervaring)( [\p{L}&]+){1,3})\P{L}*$";
    OTHER_EXPERIENCE = r"(?i)\b(user|customer|guest|client|candidate|employee|volunteer(ing)?|voluntary|years?|of)\b|^experience(d)? with\b";
    SELECTED = r"(?i)\b(selected|recent|featured|client|creative)$";
    /// "EDV: Excel, SAP" and "Technical: Python" are skills too, when they stand under no job.
    COMPUTERS = r"(?i)^(computers?|software|programming( languages)?|technical|technology|it|edv|informatique|inform[áa]tica|ofim[áa]tica)$";
    /// "Proficient in Python and SQL", where somebody says what else there is to say.
    KNOWS = r"(?i)^((highly |very )?(proficient|skilled|experienced|competent|familiar|expert) (in|with|at)|((strong|good|working|advanced|basic) )?knowledge of) ";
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

/// A section on one line: "Skills: grill, knife skills, stock control", also as one point of a list.
fn on_one_line(line: &str) -> Option<(Section, &str)> {
    let line = &line[LISTED.find(line).map_or(0, |mark| mark.end())..];
    if let Some(knows) = KNOWS.find(line) {
        return Some((Section::Skills, line[knows.end()..].trim_end_matches('.')));
    }
    let (name, rest) = line.split_once(": ")?;
    let is_computers = COMPUTERS.is_match(name.trim());
    let section = section_named(name.trim()).or(is_computers.then_some(Section::Skills))?;
    let is_list = matches!(
        section,
        Section::Skills | Section::Kit | Section::Languages | Section::Certificates
    );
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

/// "Clinical Experience", "Expérience hospitalière", "Experience in Sales": of any kind, when dates follow within three
/// lines. "User experience" is a skill.
fn heads_jobs_of_a_kind(lines: &[&str], at: usize) -> bool {
    let line = lines[at];
    KIND_OF_EXPERIENCE.is_match(line)
        && !OTHER_EXPERIENCE.is_match(line)
        && !is_title(line)
        && lines[at + 1..]
            .iter()
            .take(3)
            .any(|line| dates(line).or_else(|| from_then_on(line)).is_some())
}

/// "Tools and equipment" with another job behind it is what was used at the one before.
fn is_between_jobs(lines: &[&str], at: usize) -> bool {
    let is_on = |line: &&&str| heading_of(line).is_none_or(|heading| heading == Section::Kit);
    let mut on = lines[at + 1..].iter().take_while(is_on);
    on.any(|line| dates(line).is_some())
}

pub(super) fn sections_of<'a>(lines: &[&'a str]) -> Sections<'a> {
    let work_has_heading = lines.iter().any(|line| heading_of(line) == Some(Section::Work));
    let mut sections = Sections::default();
    let mut within = None;
    for (at, line) in lines.iter().enumerate() {
        let is_work = || !work_has_heading && heads_jobs(lines, at, within) || heads_jobs_of_a_kind(lines, at);
        let heading = heading_of(line).or_else(|| is_work().then_some(Section::Work));
        let has_jobs = matches!(within, Some(Section::Work | Section::Projects));
        let is_of_a_job = heading == Some(Section::Kit) && has_jobs && is_between_jobs(lines, at);
        if heading.is_some() && !is_of_a_job {
            within = heading;
            continue;
        }
        // Under a job or a project it says what was used there, in a summary what they say of themselves, and under
        // "Skills" it is a group of them.
        let is_part = matches!(
            within,
            Some(Section::Summary | Section::Work | Section::Projects | Section::Skills | Section::Kit)
        );
        let (within, line) = match on_one_line(line).filter(|_| !is_part) {
            Some((section, rest)) => (Some(section), rest),
            None => (within, *line),
        };
        let under = match within {
            None | Some(Section::Person) => &mut sections.top,
            Some(Section::Summary) => &mut sections.summary,
            Some(Section::Work) => &mut sections.work,
            Some(Section::Education) => &mut sections.education,
            Some(Section::Skills | Section::Kit) => &mut sections.skills,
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
            // The title and the company can stand over their dates. What stands over those is who it is about.
            let from = if found.before.is_empty() {
                at.saturating_sub(2).max(1).min(at)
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
