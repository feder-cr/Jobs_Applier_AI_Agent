//! What a text near the dates of a job can say: a title, a company, both or neither, and how well it reads as that.

use super::basics::is_title;
use super::dates::SPAN;
use super::places::{is_legal, is_only_place, is_place, is_town, split_place};
use crate::document::length;
use crate::letters::is_capital;
use crate::pattern::patterns;
use regex::Regex;

const HOW: &str =
    "(?:full[ -]time|part[ -]time|contract|contractor|permanent|temporary|seasonal|vollzeit|teilzeit|cdi|cdd)";
/// What stands in the place of a company as well: "Plumber" over "Self-employed".
const FOR_THEMSELVES: &str = "(?:self[ -]employed|freelance)";

patterns! {
    /// Words in the names of companies, shops, schools and offices.
    COMPANY = r"(?i)(?:^|\P{L})(?:ltda?|inc|llc|llp|gmbh|mbh|corp|co\.|company|group|gruppe|grupo|groupe|gruppo|labs|laborator(y|ies)|technologies|systems|solutions|industries|logistics|hospital|h[oô]pital|ospedale|ziekenhuis|clinic|clinique|cl[ií]nica|\p{L}*(klinik|klinikum|krankenhaus|schule|stiftung|werke|praxis|kanzlei|apotheke)|bank|banque|banco|banca|universit(y|ät|é|à)|universidade?|college|school|academy|council|agency|agence|agencia|agência|agenzia|department of|partners|studios?|hotel|restaurant[e]?|ristorante|trattoria|boutique|market|store|foundation|institute?|instituto?|plc|s\.?a\.?s|sarl|sp\. z o\.o|s\.?r\.?l|s\.?l\.?u?|s\.a|s\.?p\.?a|b\.?v|n\.?v|sa|ag|kg|ohg|e\.?v)(?:\P{L}|$)";
    /// The same words alone: "Manager, Logistics".
    DEPARTMENT = r"(?i)^(?:laborator(?:y|ies)|technologies|systems|solutions|logistics|hospital|clinic|school|market|store)$";
    /// The start of a sentence about the work.
    VERB = r"(?i)^(led|lead|built|managed|developed|created|designed|worked|improved|drove|owned|ran|wrote|shipped|launched|delivered|increased|reduced|cut|grew|advise|supervise|trained|helped|taught|served|handled|prepared|maintained|supported|\p{L}+ed)\b";
    /// How they worked there: "Acme Corp · Full-time", and for how long.
    KIND = format!(r"(?i)^(?:{HOW}(?:\s+[·•]\s+{SPAN})?|{SPAN})$");
    /// The same behind a company, where it is no company of its own: "Acme Corp · Freelance".
    KIND_BESIDE = format!("(?i)^(?:{HOW}|{FOR_THEMSELVES}|internship|apprenticeship)$");
    /// Work of their own, which no company stands over.
    ON_THEIR_OWN = r"(?i)\b(?:freelance|self[ -]employed|freiberuflich|selbst(?:st)?ändig|ind[ée]pendant|autónom[oa]|autônom[oa]|libero professionista|zzp)";
    /// "Assistante de direction - CDI", "Cook (part-time)".
    KIND_BEHIND = format!(r"(?i)\s*(?:[–—·•|,-]\s+{HOW}|\({HOW}\))$");
    /// Title Case or capitals, small words aside: "Head of Marketing", "UI/UX Designer", "CTO".
    TITLE_CASE = r"^\p{Lu}\S*( (\p{Lu}\S*|\d\S*|[&/–|-]|of|and|the|for|in|at|to|plc))*$";
    /// A name, with its town behind a comma or without: "Lakeside Diner", "Banque des Deux Rives, Lyon", "ladle.com".
    NAMES = r"^[«„“]?(?:[\p{Lu}\d]|\p{Ll}+(?:\p{Lu}|\.\p{L}))[\p{L}\d&./!'’»“”-]*(\s([«„“(]?[\p{Lu}\d][\p{L}\d&./!'’»“”)-]*|\p{Ll}{1,2}\p{Lu}\p{L}*|[dl]['’]\p{Lu}[\p{L}'’-]*|&|and|of|the|und|am|im|zum|zur|de|des|du|del|della|dello|di|da|do|dos|das|la|le|les|los|las|y|et|e|van|der|den|het))*(, \p{Lu}[\p{L} .'’-]*)*$";
    /// Not a title's word, but a sentence's.
    IN_SENTENCES = r"(?i)(?:^|\s)(?:the|a|an|with|to|for|and|as|at|in|our|my|on|by|from|into|across)(?:\s|$)";
    /// "VETERINARY TECHNICIAN Fernhill Animal Care", as Europass prints them.
    IN_CAPITALS = r"^((?:\p{Lu}[\p{Lu}&/-]+ ){1,5})(\p{Lu}\p{Ll}.*)$";
    BAR = r"\s+\|\s+";
    DOT = r"\s+[·•]\s+";
    AT = r"(?i)\s+(?:at|@|bei(?:\s+de[mnr])?|chez|presso|bij(?:\s+(?:de|het))?)\s+";
    DASH = r"\s+[–—-]\s+";
    COMMA = r"\s*,\s+";
    IN_BRACKETS = r"^(.+?)\s*\(([^()]+)\)$";
    /// "Acme Ltd.", and all that end in a single letter: "S.A. de C.V.", "P.C.", "e.V.".
    SHORT_FORM = r"\b(Ltd|LTD|Inc|INC|Corp|CORP|Co|CO|Pvt|Pte|Pty|Ltda|Lda|Bros|\p{L})\.$";
    /// "Bachelor of Arts", "B.Tech Mechanical Engineering", "Diplôme d'infirmier", but not "Master Electrician".
    STUDIED = r"(?i)^(?:bachelor|b\.?\s?(?:a|sc?|e|com|eng|tech)\b|m\.?\s?(?:a|sc|eng|tech)\b|dipl[ôo]me d|(?:master|associate|diploma|certificate|degree|licence|licenciatura|laurea|grado|máster|mestrado)(?:['’]?s)?(?: degree)? (?:of|in|en|de|em|di)\b)";
    /// Words that say what someone is and go with any work. The names of the trades stand in the lists of `matching`.
    ROLE = r"(?i)\b(advis[eo]r|agent|apprentice|attendant|broker|chief|guard|handler|helper|hostess|machinist|principal|surveyor|trainee|volunteer|worker|internship|apprenticeship|c[a-z]o|[se]vp)s?\b|^(\p{L}+ )*partner\b";
    ROLE_DE = r"(?i)(^|\s|-)\p{L}*(anwältin|arbeiter|ärztin|aushilfe|azubi|auszubildender?|fachkraft|helfer|köchin|meister|monteur|planer|praktikant|praktikum|referent|student|vertreter)(in)?\b";
    ROLE_FR = r"(?i)\b(alternante?|analyste|apprentie?|assistante?|avocate|chargée?|chauffeur|conduct(eur|rice)|conseill(er|ère)|direct(eur|rice)|éducat(eur|rice)|employée?|gestionnaire|hôte(sse)?|ingénieure?|préparat(eur|rice)|responsable|stagiaire|technicien(ne)?)\b";
    ROLE_ES = r"(?i)\b(analista|asesora?|auxiliar|ayudante|becari[oa]|conductora?|coordinadora?|dependienta|directora?|encargad[oa]|ingenier[oa]|jef[ea]|maestra|moz[oa]|técnic[oa]|vendedora?)\b";
    ROLE_PT = r"(?i)\b(assistente|coordenadora?|diretora?|engenheir[oa]|estagiári[oa]|gerente)\b";
    ROLE_IT = r"(?i)\b(addett[oa]|avvocata|commessa|cuoca|impiegat[oa]|ingegnere|operaia|responsabile|stagista|tecnic[oa]|tirocinante|tirocinio)\b";
    ROLE_NL = r"(?i)\b\p{L}*(beheerder|medewerker|stagiaire?)\b";
}

/// A title, by the words that say one in any work, or by the name of a trade. A degree has such a name too.
pub(super) fn is_role(text: &str) -> bool {
    const LONGEST: usize = 80;
    let roles = [&ROLE, &ROLE_DE, &ROLE_FR, &ROLE_ES, &ROLE_PT, &ROLE_IT, &ROLE_NL];
    length(text) <= LONGEST
        && (is_title(text)
            || roles.iter().any(|role| role.is_match(text))
            || !STUDIED.is_match(text) && matching::names_work(text))
}

pub(super) fn is_company(text: &str) -> bool {
    COMPANY.is_match(text) && !DEPARTMENT.is_match(text)
}

pub(super) fn is_on_their_own(title: &str) -> bool {
    ON_THEIR_OWN.is_match(title)
}

/// The rest of a line that broke. Not "iOS Developer", "ladle.com" or "ab-drogerie markt GmbH".
pub(super) fn goes_on(line: &str) -> bool {
    line.starts_with(char::is_lowercase) && !is_role(line) && !NAMES.is_match(line) && !line.split(' ').any(is_legal)
}

/// It ends with a sign for that, and not with a short form such as "Ltd.". "Ladle!" is too short for a sentence.
fn ends_as_a_sentence(text: &str) -> bool {
    text.ends_with([';', ':', '?'])
        || text.ends_with(['.', '!']) && text.split(' ').count() > 3 && !SHORT_FORM.is_match(text)
}

/// "Partnered with the product manager" is no title and no company, but "Registered Nurse", "United Parcel" and "Assistant to
/// the director" are.
pub(super) fn is_about_the_work(text: &str) -> bool {
    const OF_TITLES: [&str; 6] = [
        "registered",
        "certified",
        "licensed",
        "skilled",
        "qualified",
        "experienced",
    ];
    let first = text.split(' ').next().unwrap_or_default().to_lowercase();
    // "Lead developer" and "Embedded software engineer" are someone, "Trained new cooks" is not.
    let is_someone = |text: &str| {
        let title = text.split([',', '–', '—']).next().unwrap_or_default().trim_end();
        is_role(title) && !title.ends_with('s') && !IN_SENTENCES.is_match(title)
    };
    let is_done = VERB.is_match(text) && !OF_TITLES.contains(&first.as_str()) && !is_someone(text);
    let is_sentence = || {
        // "The Copper Ladle – Line cook", but not "The kitchen was moved".
        let named = text.strip_prefix("The ").filter(|rest| rest.starts_with(is_capital));
        let text = named.unwrap_or(text);
        let small = IN_SENTENCES.find(text);
        small.is_some_and(|word| !is_role(&text[..word.start()])) && !is_someone(&text.replace(" and ", " "))
    };
    ends_as_a_sentence(text) || !TITLE_CASE.is_match(text) && (is_done || is_sentence())
}

/// A line that says only where or how they worked.
pub(super) fn is_aside(line: &str) -> bool {
    is_only_place(line) || KIND.is_match(line)
}

/// How well a text reads as a title. None when it cannot be one.
pub(super) fn as_title(text: &str) -> Option<i32> {
    const MOST_WORDS: usize = 10;
    if is_only_place(text) || is_about_the_work(text) || text.split(' ').count() > MOST_WORDS {
        return None;
    }
    Some(match (is_role(text), is_company(text)) {
        (true, false) => 3,
        (true, true) => 1,
        (false, false) if NAMES.is_match(text) => 0,
        (false, false) => -1,
        (false, true) => -2,
    })
}

/// How well a text reads as the name of a company. None when it cannot be one.
pub(super) fn as_company(text: &str, has_its_place: bool) -> Option<i32> {
    const MOST_WORDS: usize = 9;
    if is_only_place(text) || is_about_the_work(text) || text.split(' ').count() > MOST_WORDS {
        return None;
    }
    let is_a_name = has_its_place || NAMES.is_match(text);
    match (is_company(text), is_role(text)) {
        (true, false) => Some(3),
        (true, true) => Some(1),
        (false, false) if has_its_place => Some(3),
        (false, true) if has_its_place => Some(0),
        (false, true) => is_a_name.then_some(-1),
        // "Sucrerie nationale du Nord": only where nothing reads better.
        (false, false) => Some(if is_a_name { 1 } else { -2 }),
    }
}

/// The name of a company, how well it reads as one, and the place that stood with it: "Acme, Austin, TX", "Lichtung Studio
/// (Hamburg)", "Praxis Lindner, Kassel".
#[derive(Debug, Clone)]
struct Company {
    name: String,
    place: Option<String>,
    worth: Option<i32>,
}

/// "Acme, Berlin, Germany" is surely a company with its place. "Hannover, Niedersachsen, Deutschland" can be a place alone.
fn is_surely_placed(text: &str, name: &str) -> bool {
    !(is_place(text) && is_town(name) && !is_company(name))
}

impl Company {
    fn of(text: &str, place: Option<String>, is_sure: bool) -> Self {
        let new = |name: &str, place: Option<String>, is_sure: bool| Self {
            name: name.to_owned(),
            worth: as_company(name, is_sure),
            place,
        };
        if let Some(split) = split_place(text, is_company) {
            return new(&split.name, Some(split.location), is_surely_placed(text, &split.name));
        }
        let behind = |sign: &Regex| {
            let last = sign.find_iter(text).last()?;
            Some((&text[..last.start()], &text[last.end()..]))
        };
        let in_brackets = || {
            let found = IN_BRACKETS.captures(text)?;
            Some((found.get(1)?.as_str(), found.get(2)?.as_str()))
        };
        let is_there = |(name, town): &(&str, &str)| {
            is_town(town) && !KIND_BESIDE.is_match(town) && !is_company(town) && !is_role(town) && !name.contains(',')
        };
        let towns = [in_brackets(), behind(&BAR), behind(&COMMA), behind(&DASH)];
        match towns.into_iter().flatten().find(is_there) {
            Some((name, town)) => new(name, Some(town.to_owned()), false),
            None => new(text, place, is_sure),
        }
    }
}

/// A text beside the dates or in a line near them, and what it can be.
#[derive(Debug, Clone)]
pub(super) struct Text {
    written: String,
    parts: Vec<String>,
    /// A bar, a dot or "at" stands between its parts. A comma or a dash can stand in a title as well.
    is_parted: bool,
    place: Option<String>,
    as_title: Option<i32>,
    company: Company,
}

impl Text {
    pub fn new(written: &str) -> Self {
        let mut rest = KIND_BEHIND.replace(written, "").into_owned();
        let in_capitals = IN_CAPITALS
            .captures(&rest)
            .map(|found| [found[1].trim().to_owned(), found[2].to_owned()]);
        if let Some([title, company]) = in_capitals.filter(|[title, company]| is_role(title) && !is_role(company)) {
            return Self::of(rest, vec![&title, &company], true, None, false);
        }
        let (mut place, mut is_sure) = (None, true);
        for sign in [&*BAR, &DOT, &AT] {
            let all = || sign.split(&rest).filter(|part| !part.is_empty());
            let mut parts: Vec<&str> = all().filter(|part| !KIND_BESIDE.is_match(part)).collect();
            if parts.is_empty() {
                // "Self-employed" alone stands where the company would.
                parts.extend(all().next());
            }
            let (places, parts): (Vec<&str>, Vec<&str>) = parts.into_iter().partition(|part| is_only_place(part));
            place = place.or(places.first().map(|place| (*place).to_owned()));
            if parts.len() > 1 {
                return Self::of(parts.join(" | "), parts, true, place, is_sure);
            }
            rest = parts.concat();
        }
        if let Some(split) = split_place(&rest, is_company) {
            is_sure = is_surely_placed(&rest, &split.name);
            (rest, place) = (split.name, Some(split.location));
        }
        let mut parts: Vec<&str> = DASH.split(&rest).collect();
        if parts.len() == 1 {
            parts = COMMA.split(&rest).collect();
        }
        Self::of(rest.clone(), parts, false, place, is_sure)
    }

    fn of(written: String, parts: Vec<&str>, is_parted: bool, place: Option<String>, is_sure: bool) -> Self {
        let has_a_company = parts.len() > 1 && parts.iter().any(|part| is_company(part) && !is_legal(part));
        Self {
            as_title: as_title(&written).map(|worth| if is_parted || has_a_company { worth - 2 } else { worth }),
            company: Company::of(&written, place.clone(), is_sure && place.is_some()),
            parts: parts.into_iter().map(str::to_owned).collect(),
            written,
            is_parted,
            place,
        }
    }

    pub fn has_parts(&self) -> bool {
        self.parts.len() > 1
    }

    /// It can be a title or a company.
    pub fn can_head(&self) -> bool {
        self.as_title.is_some() || self.company.worth.is_some()
    }
}

/// What the lines say of a job, and how well that reads.
#[derive(Debug, Clone, Default)]
pub(super) struct Said {
    pub title: String,
    pub company: String,
    pub place: Option<String>,
    pub worth: i32,
    /// All of it, when the company can be a part of the title: "Registered Nurse, Telemetry".
    pub whole: Option<String>,
}

impl Said {
    /// The title and the company in a text each.
    pub fn by_two(title: &Text, company: &Text) -> Option<Self> {
        let Company { name, place, worth } = company.company.clone();
        Some(Self {
            title: title.written.clone(),
            company: name,
            place: place.or(title.place.clone()),
            worth: title.as_title? + worth?,
            whole: None,
        })
    }

    /// Both in one text: "Engineer, Acme", "Acme, Austin — Engineer".
    pub fn by_one(text: &Text, is_company_first: bool) -> Option<Self> {
        let Text { parts, .. } = text;
        let only = |title: &str, company: &str, worth| Self {
            title: title.to_owned(),
            company: company.to_owned(),
            place: text.place.clone(),
            worth,
            whole: None,
        };
        let whole = || match is_company(&text.written) && !is_role(&text.written) {
            true => only("", &text.written, 1),
            false => only(&text.written, "", text.as_title.unwrap_or(-1)),
        };
        if parts.len() == 1 {
            return (!is_company_first).then(whole);
        }
        let (title, company) = if is_company_first {
            let title = (1..parts.len())
                .find(|at| is_role(&parts[*at]))
                .unwrap_or(parts.len() - 1);
            let others = [&parts[..title], &parts[title + 1..]].concat();
            (parts[title].clone(), others.join(", "))
        } else {
            // "Registered Nurse, Emergency, Lakeside Hospital": what stands between belongs to the title.
            let company = (1..parts.len())
                .find(|at| is_company(&parts[*at]) && !is_legal(&parts[*at]))
                .unwrap_or(1);
            (parts[..company].join(", "), parts[company..].join(", "))
        };
        let Company { name, place, worth } = Company::of(&company, text.place.clone(), text.place.is_some());
        let as_title = as_title(&title).unwrap_or(-1);
        match worth {
            Some(worth) => {
                let is_named = is_company(&name) || is_company_first && !is_role(&name);
                let is_sure = text.is_parted || place.is_some() || is_named;
                Some(Self {
                    title,
                    company: name,
                    place,
                    worth: as_title + worth - i32::from(!is_sure),
                    whole: (!is_sure && !is_company_first).then(|| text.written.clone()),
                })
            }
            None if text.is_parted => Some(only(&title, &company, as_title)),
            None => (!is_company_first).then(whole),
        }
    }
}
