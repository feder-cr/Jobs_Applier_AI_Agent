//! Jobs from the lines under "Experience": where each starts, and which line is its title, its company and its place.

use super::basics::is_title;
use super::dates::{Dates, dates, since};
use super::places::{is_place, split_place};
use super::unmarked;
use crate::document::{Work, length};
use crate::letters::is_small;
use crate::pattern::patterns;

patterns! {
    COMPANY = r"(?i)\b(ltd|inc|llc|gmbh|corp|co\.|company|group|labs|technologies|hospital|bank|university|council|agency|partners|studio|plc|sa|ag)\b";
    VERB = r"(?i)^(led|lead|built|managed|developed|created|designed|worked|improved|drove|owned|ran|wrote|shipped|launched|delivered|increased|reduced|cut|grew|advise|supervise|trained|helped|taught|served|handled|prepared|maintained|supported)\b";
    /// How they worked there, after the company: "Acme Corp · Full-time".
    KIND = r"(?i)\s*·\s*(full-time|part-time|contract|self-employed|freelance|internship|apprenticeship|seasonal|temporary)$";
    /// Title Case or capitals, small words aside: "Head of Marketing", "UI/UX Designer", "CTO".
    TITLE_CASE = r"^\p{Lu}\S*( (\p{Lu}\S*|of|and|&|the|for|in|at|to))*$";
    /// A name, with its town behind a comma or without: "Lakeside Diner", "Banque des Deux Rives, Lyon".
    NAMES = r"^\p{Lu}[\p{L}\d&.'’-]*(\s(\p{Lu}[\p{L}\d&.'’-]*|&|and|of|the|und|de|des|du|del|della|di|da|do|la|le|les|los|las|y|et|e|van|der))*(, \p{Lu}[\p{L} .'’-]*)?$";
    CAPITAL_OR_DIGIT = r"^[\p{Lu}\d]";
    CAPITAL_IN_FIRST = r"^\S*\p{Lu}";
    /// Not a title's word, but a sentence's.
    IN_SENTENCES = r"(?i)\b(the|a|an|with|to|for|and|as|at|in|our|my|on|by|from|into|across)\b";
    BAR = r"\s+\|\s+";
    DOT = r"\s+[·•]\s+";
    SHORT_FORM = r"\b(Ltd|LTD|Inc|INC|Corp|CORP|Co|CO|Pvt|Pte|Pty|S\.A|S\.L|S\.p\.A|S\.r\.l|B\.V|N\.V|e\.V|o\.o)\.$";
    NUMBERED = r"^\d{1,2}[.)]\s+(\p{Lu}.*[^.;:])$";
    AT = r"(?i)\s+at\s+|\s*[,@]\s+|\s+[–—-]\s+";
    BESIDE_PLACE = r"\s[—–|]\s";
    CITY_AND_COUNTRY = r"^\p{Lu}[\p{L} .'-]*, \p{Lu}[\p{L} .'-]*$";
    TWO_CAPITALS = r"\p{Lu}{2}";
    /// "Promoted Mar 2020": something done, not a company.
    DONE = r"(?i)^\p{L}+ed\b";
    /// "Employee of the Month Jun 2019".
    OF_THE = r"(?i)\bof the\b";
    /// Titles that the basics' list leaves out: "Founder & CEO", "VP Sales", "Partner".
    EXECUTIVE = r"(?i)\b(c[a-z]o|s?vp|evp|partner|principal|chief)\b";
    TITLE_WORD = r"^[\p{Lu}\d&(]|^(of|and|for|the|then|de|du|des|y|e|und)$";
    TITLE_AT = r"(?i)^(.+)\s(?:at|@)\s(.+)$";
    /// More words of titles, which say one where a job stands. In other places they can be a name or a thing: "Emma Cook".
    ROLE = r"(?i)\b(adviser|advisor|agent|apprentice|assembler|attendant|baker|banker|bartender|bookkeeper|broker|caregiver|carer|carpenter|cleaner|coach|cook|counsell?or|courier|dentist|dishwasher|dispatcher|educator|estimator|foreman|gardener|guard|hairdresser|handler|helper|host|hostess|housekeeper|inspector|instructor|janitor|journalist|laborer|labourer|librarian|loader|machinist|merchandiser|midwife|nanny|packer|painter|paramedic|photographer|picker|plumber|porter|principal|psychologist|roofer|salesperson|server|stocker|stylist|superintendent|surveyor|teller|tester|trainee|trainer|translator|tutor|underwriter|volunteer|waiter|waitress|welder|worker)s?\b";
    ROLE_DE = r"(?i)(^|\s|-)\p{L}*(arbeiter|arzt|ärztin|azubi|auszubildender?|bäcker|berater|buchhalter|elektroniker|elektriker|erzieher|konstrukteur|fachkraft|fahrer|friseur|gärtner|helfer|installateur|kellner|koch|köchin|maler|maurer|meister|mechatroniker|monteur|planer|praktikant|referent|schlosser|schweißer|student|tischler|vertreter)(in)?\b";
    ROLE_FR = r"(?i)\b(agent|aide-soignante?|alternante?|analyste|apprentie?|assistante?|avocate?|caissi(er|ère)|chargée?|chauffeur|chef|commerciale?|comptable|conduct(eur|rice)|conseill(er|ère)|cuisini(er|ère)|direct(eur|rice)|développeu(r|se)|éducat(eur|rice)|électricien|employée?|enseignante?|gestionnaire|hôte(sse)?|infirmi(er|ère)|ingénieure?|juriste|magasini(er|ère)|maçon|mécanicien|opérat(eur|rice)|plombier|préparat(eur|rice)|professeure?|réceptionniste|responsable|secrétaire|serveu(r|se)|stagiaire|technicien(ne)?|vendeu(r|se))\b";
    ROLE_ES = r"(?i)\b(abogad[oa]|administrativ[oa]|analista|asesora?|auxiliar|becari[oa]|cajer[oa]|camarer[oa]|cociner[oa]|comercial|conductora?|contable|contadora?|coordinadora?|dependient[ae]|desarrolladora?|directora?|diseñadora?|electricista|encargad[oa]|enfermer[oa]|gerente|ingenier[oa]|jef[ea]|limpiadora?|maestr[oa]|mecánic[oa]|moz[oa]|operari[oa]|profesora?|programadora?|recepcionista|repartidora?|secretari[oa]|técnic[oa]|vendedora?)\b";
    ROLE_PT = r"(?i)\b(advogad[oa]|assistente|atendente|cozinheir[oa]|coordenadora?|desenvolvedora?|eletricista|enfermeir[oa]|engenheir[oa]|estagiári[oa]|garçom|garçonete|motorista|operadora?|professora?|técnic[oa])\b";
    ROLE_IT = r"(?i)\b(addett[oa]|autista|avvocat[oa]|camerier[ea]|commess[oa]|consulente|contabile|cuoc[oa]|elettricista|impiegat[oa]|infermier[ea]|ingegnere|insegnante|magazzinier[ea]|operai[oa]|ragionier[ea]|responsabile|segretari[oa]|stagista|sviluppatore|tecnic[oa]|tirocinante)\b";
    ROLE_NL = r"(?i)\b\p{L}*(adviseur|begeleider|beheerder|boekhouder|chauffeur|docent|kok|leraar|medewerker|monteur|ontwikkelaar|stagiaire?|verkoper|verpleegkundige|verzorgende)\b";
}

fn is_company(text: &str) -> bool {
    COMPANY.is_match(text)
}

/// A title, by the words that say one anywhere and by those that say one where a job stands.
fn is_role(text: &str) -> bool {
    let roles = [&ROLE, &ROLE_DE, &ROLE_FR, &ROLE_ES, &ROLE_PT, &ROLE_IT, &ROLE_NL];
    is_title(text) || roles.iter().any(|role| role.is_match(text))
}

fn is_marked(line: &str) -> bool {
    unmarked(line).is_some()
}

fn word_count(line: &str) -> usize {
    line.split(' ').count()
}

fn last_word(line: &str) -> &str {
    line.rsplit(' ').next().unwrap_or_default()
}

/// It ends with a sign for that, and not with a short form such as "Ltd.".
fn ends_as_a_sentence(line: &str) -> bool {
    line.ends_with(['.', ';', ':', '!', '?']) && !SHORT_FORM.is_match(line)
}

/// A line that can be a company's name: short, with a capital, no sentence.
fn can_be_company(line: &str) -> bool {
    length(line) <= 60
        && word_count(line) <= 7
        && CAPITAL_OR_DIGIT.is_match(line)
        && !ends_as_a_sentence(line)
        && !is_marked(line)
        && !VERB.is_match(line)
        && dates(line).is_none()
}

/// "Lakeside Studio · Product Designer", but not "Product Manager at Acme · Full-time".
fn is_dotted(text: &str) -> bool {
    let roles = DOT.split(text).filter(|part| is_role(part)).count();
    roles == 1 && DOT.is_match(text) && !KIND.is_match(text)
}

/// "Engineer, Acme", "Engineer at Acme", "Acme | Engineer": the title and the company, told apart by their words.
fn title_and_company(text: &str) -> (String, String) {
    // A bar says it best: "Registered Nurse, Emergency | Lakeside Hospital".
    let between = if BAR.is_match(text) {
        &BAR
    } else if is_dotted(text) {
        &DOT
    } else {
        &AT
    };
    let mut parts = between.split(text).map(str::trim).filter(|part| !part.is_empty());
    let first = parts.next().unwrap_or_default().to_owned();
    let second = parts.collect::<Vec<_>>().join(", ");
    let is_only_second = |says_title: fn(&str) -> bool| !says_title(&first) && says_title(&second);
    let neither = !is_title(&first) && !is_title(&second);
    let swapped =
        !second.is_empty() && (is_company(&first) || is_only_second(is_title) || (neither && is_only_second(is_role)));
    if swapped { (second, first) } else { (first, second) }
}

/// "iOS Developer", "Senior software engineer": a few words that end in a title's word, and no sentence.
fn is_plain_title(line: &str) -> bool {
    word_count(line) <= 4
        && CAPITAL_IN_FIRST.is_match(line)
        && is_role(last_word(line))
        && !VERB.is_match(line)
        && !IN_SENTENCES.is_match(line)
}

/// "Title / Company / dates" on three lines: the title two lines up, a company between.
fn is_stacked(above: &str, line: &str) -> bool {
    if is_marked(above) || dates(above).is_some() || length(above) > 80 || ends_as_a_sentence(above) {
        return false;
    }
    if KIND.is_match(line) {
        return true;
    }
    let placed = split_place(line, is_company).is_some();
    is_role(above)
        && word_count(above) <= 6
        && !is_title(line)
        && can_be_company(line)
        // Over "Initech — Austin, TX" it must read as a title: "Lead the engineering team" is a point without its bullet.
        && (!(placed && BESIDE_PLACE.is_match(line)) || TITLE_CASE.is_match(above) || is_plain_title(above))
        && (placed || is_company(line) || NAMES.is_match(line))
}

/// A company beside dates, under its title. The company can have its place with it: "Acme, Austin, TX".
fn is_title_over(title: &str, company: &str) -> bool {
    let has_its_place = || split_place(company, is_company).is_some() || NAMES.is_match(company);
    let is_alone = || !company.contains(['|', ',', '@']) || !is_role(company) && has_its_place();
    TITLE_CASE.is_match(title)
        && !is_title(company)
        && is_alone()
        && is_role(title)
        && word_count(title) <= 6
        && !is_marked(title)
        && !VERB.is_match(title)
        && !ends_as_a_sentence(title)
        && dates(title).is_none()
}

/// Europass: "01/03/2019 – CURRENT Berlin, Germany" over the role in capitals.
fn is_europass(line: &str, place: &str, previous: Option<&str>, next: &str) -> bool {
    let in_capitals = |text: &str| text == text.to_uppercase();
    line.starts_with(|one: char| one.is_ascii_digit())
        && previous.is_none_or(|line| !is_title(line) || in_capitals(line))
        && CITY_AND_COUNTRY.is_match(place)
        && !is_company(place)
        && in_capitals(next)
        && TWO_CAPITALS.is_match(next)
        && dates(next).is_none()
}

/// The dates on a line that starts a job: a range, or a start alone where a title and a company stand around it.
fn dated_at<'a>(lines: &[&'a str], at: usize) -> Option<Dates<'a>> {
    let line = lines.get(at)?;
    if let Some(range) = dates(line) {
        return Some(range);
    }
    let start = since(line)?;
    let Dates { before, after, .. } = start;
    let under_its_title = || {
        let previous = at.checked_sub(1).map(|above| lines[above]);
        after.is_empty()
            && can_be_company(before)
            && !DONE.is_match(before)
            && !OF_THE.is_match(before)
            && previous.is_some_and(|title| is_title_over(title, before))
    };
    let over_its_company = || {
        is_role(if before.is_empty() { after } else { before })
            && lines
                .get(at + 1)
                .is_some_and(|next| can_be_company(next) && !is_title(next))
    };
    (start.alone() || under_its_title() || over_its_company()).then_some(start)
}

/// "Alpenstack 2021 – Present" over "Senior Account Manager".
fn is_company_first(head: &str, next: &str) -> bool {
    word_count(next) <= 8 && !next.ends_with(['.', ';']) && is_role(last_word(next)) && !is_title(head)
}

/// Written as a title, not a point that ends in a title's word: "Partnered with the product manager".
fn reads_as_title(line: &str) -> bool {
    !DONE.is_match(line) && line.split(' ').all(|word| TITLE_WORD.is_match(word))
}

/// Dates on a line of their own over "Engineering Manager at Fieldwise".
fn head_under(found: &Dates, previous: Option<&str>, next: Option<&str>) -> Option<(String, String)> {
    if !found.alone() || previous.is_some_and(can_be_company) {
        return None;
    }
    let head = TITLE_AT.captures(next?)?;
    let (position, name) = (&head[1], &head[2]);
    let title = (is_role(position) || EXECUTIVE.is_match(position)) && reads_as_title(position);
    let fits = title && can_be_company(&format!("{position} {name}"));
    fits.then(|| (position.trim().to_owned(), name.trim().to_owned()))
}

/// Dates in a margin, drawn before the title, with the company under it: "04/2019 – heute | Einkaufsleiter".
fn is_title_beside(found: &Dates, next: Option<&str>) -> bool {
    found.before.is_empty() && is_role(found.after) && !is_company(found.after) && next.is_some_and(can_be_company)
}

/// The line over "Backend Engineer Jan 2019 – Feb 2022" is its company, not the end of the last job's points.
fn is_company_over(line: &str, title: &str, first: bool) -> bool {
    !is_marked(line)
        && !VERB.is_match(line)
        && !DONE.is_match(line)
        && (split_place(line, is_company).is_some()
            || (can_be_company(line) && reads_as_title(line) && (first || is_role(title) || is_company(line))))
}

/// What a line of dates and the lines around it say of its job.
#[derive(Default)]
struct Head<'a> {
    position: String,
    name: String,
    location: Option<&'a str>,
    /// A line before the dates that seemed the last job's point.
    back: Option<&'a str>,
    /// The next line belongs to it.
    next: bool,
}

fn head_of<'a>(lines: &[&'a str], at: usize, found: &Dates<'a>, last: Option<&Work>) -> Head<'a> {
    let (before, after) = (found.before, found.after);
    let above = |by| at.checked_sub(by).map(|at| lines[at]);
    let (previous, next) = (above(1), lines.get(at + 1).copied());
    let head = |position: &str, name: &str| Head {
        position: position.to_owned(),
        name: name.to_owned(),
        ..Head::default()
    };
    if found.alone()
        && let (Some(title), Some(company)) = (above(2), previous)
        && is_stacked(title, company)
    {
        return Head {
            back: Some(title),
            ..head(title, &KIND.replace(company, ""))
        };
    }
    if !before.is_empty()
        && after.is_empty()
        && let Some(title) = previous.filter(|line| is_title_over(line, before))
        && last.is_none_or(|last| last.position != title)
    {
        // Under a title "Oakline, Manchester" is a company in its town, and no company that is called so.
        let in_town = before
            .split_once(", ")
            .filter(|_| split_place(before, is_company).is_none());
        let (name, town) = in_town.map_or((before, None), |(name, town)| (name, Some(town)));
        return Head {
            back: Some(title),
            location: town,
            ..head(title, name)
        };
    }
    if before.is_empty()
        && let Some(role) = next.filter(|next| is_europass(lines[at], after, previous, next))
    {
        let (position, name) = title_and_company(role);
        return Head {
            position,
            name,
            location: Some(after),
            next: true,
            back: None,
        };
    }
    if is_title_beside(found, next) {
        return Head {
            next: true,
            ..head(after, next.unwrap_or_default())
        };
    }
    if let Some((position, name)) = head_under(found, previous, next) {
        return Head {
            position,
            name,
            next: true,
            ..Head::default()
        };
    }
    let over = || previous.filter(|line| !is_marked(line) && dated_at(lines, at - 1).is_none());
    let written = if before.is_empty() {
        over().unwrap_or_default()
    } else {
        before
    };
    // The company: after the dates, on the next line, or in the title. Not on the next line when that heads the next job,
    // a line of dates under it.
    let heads_the_next = || dated_at(lines, at + 2).is_some_and(|dates| dates.before.is_empty());
    if let Some(under) = next.filter(|next| after.is_empty() && can_be_company(next) && !heads_the_next()) {
        let first = is_company_first(written, under) && (!before.is_empty() || reads_as_title(under));
        return Head {
            next: true,
            ..if first {
                head(under, written)
            } else {
                head(written, under)
            }
        };
    }
    // "Lakeside Studio · Product Designer" over "2019 – 2022 · Hamburg" has its company already, and so has "Nurse, Lakeside
    // Clinic" over "2019 – 2022, Austin, TX".
    let after = after.trim_start_matches([',', ' ']);
    let has_both = || is_dotted(written) || is_place(after) && !title_and_company(written).1.is_empty();
    let place = (before.is_empty() && has_both()).then_some(after);
    if !after.is_empty() && place.is_none() {
        return head(written, after);
    }
    let (position, name) = title_and_company(written);
    let company = previous.filter(|line| {
        name.is_empty()
            && !before.is_empty()
            && last.is_none_or(|last| last.name != *line)
            && is_company_over(line, before, last.is_none())
    });
    Head {
        position,
        name: company.map_or(name, str::to_owned),
        location: place.filter(|place| !place.is_empty()),
        back: company,
        next: false,
    }
}

/// A line read as the last job's point that heads the next job: taken back, also from the end of a wrapped point.
fn take_back(job: &mut Work, line: &str) {
    let Some(last) = job.highlights.last_mut() else { return };
    if last == line {
        job.highlights.pop();
    } else if let Some(rest) = last.strip_suffix(line).and_then(|rest| rest.strip_suffix(' ')) {
        *last = rest.to_owned();
    }
}

/// "2. Site Engineer": jobs can have numbers, and the title has none.
fn without_number(line: &str) -> &str {
    let title = NUMBERED.captures(line).and_then(|numbered| numbered.get(1));
    let title = title.filter(|title| is_role(title.as_str()) && word_count(title.as_str()) <= 6);
    title.map_or(line, |title| title.as_str())
}

pub(super) fn work_of(lines: &[&str]) -> Vec<Work> {
    let lines: Vec<&str> = lines.iter().map(|line| without_number(line)).collect();
    let lines = &lines[..];
    let mut jobs: Vec<Work> = Vec::new();
    let mut bulleted = false;
    let mut taken = None;
    for (at, line) in lines.iter().enumerate() {
        if taken == Some(at) {
            continue;
        }
        if let Some(found) = dated_at(lines, at) {
            let Head {
                position,
                name,
                location,
                back,
                next,
            } = head_of(lines, at, &found, jobs.last());
            if let (Some(line), Some(last)) = (back, jobs.last_mut()) {
                take_back(last, line);
            }
            if next {
                taken = Some(at + 1);
            }
            bulleted = false;
            let (name, location) = match split_place(&name, is_company) {
                Some(split) => (split.name, Some(split.location)),
                None => (name, location.map(str::to_owned)),
            };
            let Dates {
                start: start_date,
                end: end_date,
                ..
            } = found;
            jobs.push(Work {
                name,
                position,
                location,
                start_date,
                end_date,
                highlights: Vec::new(),
            });
            continue;
        }
        let Some(last) = jobs.last_mut() else { continue };
        // The line over a line of dates is that job's heading, unless its heading is under it.
        let after = lines.get(at + 2).copied();
        let heads = |following: Dates| {
            following.before.is_empty()
                && head_under(&following, Some(line), after).is_none()
                && !is_title_beside(&following, after)
        };
        let marked = unmarked(line);
        if marked.is_none() && dated_at(lines, at + 1).is_some_and(heads) {
            continue;
        }
        let text = marked.unwrap_or(line);
        // A point goes on in the next line: in lower case, or without the mark that the job's points have.
        let goes_on = |_: &&mut String| marked.is_none() && (bulleted || text.starts_with(is_small));
        match last.highlights.last_mut().filter(goes_on) {
            Some(point) => *point = format!("{point} {text}"),
            None => last.highlights.push(text.to_owned()),
        }
        bulleted |= marked.is_some();
    }
    jobs
}
