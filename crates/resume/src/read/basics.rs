//! Who the resume is about, from the lines over its first heading.

use super::places::{
    is_around, is_country, is_home, is_place, is_place_word, is_region_of_north_america, split_place, with_its_comma,
};
use super::postcodes::{coded, is_postcode_in, is_street};
use crate::document::length;
use crate::letters::is_capital;
use crate::pattern::patterns;
use contract::WebProfile;
use regex::{Captures, Match, Regex};
use std::ops::Range;
use std::sync::LazyLock;

patterns! {
    /// Words that make a line a job title: "Education & Outreach Manager", "Einkaufsleiterin".
    TITLE = r"(?i)\b(engineer|developer|manager|programmer|designer|analyst|nurse|teacher|director|lead|head|specialist|consultant|assistant|intern|officer|scientist|architect|accountant|associate|representative|coordinator|administrator|technician|writer|editor|chef|electrician|therapist|pharmacist|lawyer|paralegal|recruiter|advocate|founder|owner|president|vp|executive|supervisor|researcher|fellow|professor|lecturer|tutor|planner|auditor|controller|strategist|producer|physician|secretary|receptionist|clerk|mechanic|operator|driver|cashier|barista|buyer|\p{L}*(leiter|entwickler|ingenieur|berater|assistent|mitarbeiter|pfleger|lehrer|einkäufer|verkäufer|mechaniker|techniker|bearbeiter|kaufmann|kauffrau)(in)?)\b";
    EMAIL = r"[\w.+-]+@[\w-]+(\.[\w-]+)+";
    PHONE = r"\+?\(?\d[\d ()./-]{6,}\d";
    DAY_OR_YEARS = r"^\d{1,2}[./-]\d{1,2}[./-]\d{2,4}$|^\d{4}[ ./-]";
    /// With a path, with its scheme, or bare. What stands around an address is looked at and not taken.
    ADDRESS = r"(?i)(?:^|[^\w.-])(?<path>(https?://)?(www\.)?[\w-]+(\.[\w-]+)+/[^\s|,;]*)|\b(?<scheme>https?://[^\s|,;]+)|(?:^|[^\w@.-])(?<bare>([a-z\d-]+\.)+(com|org|net|io|dev|app|co|me|ai|info|page|site|tech|eu|de|uk|fr|ca|us|ch|at|nl|es|it|pl|se|in|br))(?:[^\w@.-]|$)";
    HTTP = r"(?i)^https?:";
    CONTACT = r"(?i)https?://|www\.|linkedin|github";
    HEADLINE_OF_A_RESUME = r"(?i)^(r[eé]sum[eé]|cv|formato europeo.*)$|\bcurr[ií]culum\b";
    NAME = r"^\p{L}[\p{L}'’.-]*( \p{L}[\p{L}'’.-]*){1,4}$";
    NOT_NAMES = r"(?i)^(resume|résumé|cv|curr[ií]culum|v[ií]tae|lebenslauf|portfolio|contact|email|phone|profile|about|summary|skills|experience|education)$";
    ONE_NAME = r"^\p{Lu}[\p{L}'’.-]+$";
    /// Before a comma, not a city: "Remote", a company, a school or a degree.
    NOT_A_CITY = r"(?i)^(remote|hybrid|worldwide)$|\b(corp|inc|ltd|llc|gmbh|plc|group|bsc|ba|bs|msc|ma|ms|mba|phd|bachelor|master)\b|\b(college|university|school|institute|academy)$|^(university|college|school) of\b";
    /// "Name: Dana Whitlock", as forms and German resumes write it, and "Name   Dana Whitlock" in a table.
    CALLED = r"(?i)^((name|nom|nome|nombre|naam|address|phone|telephone|mobile|tel|e-?mail|website|anschrift|adresse|wohnort|telefon|mobil)\.?\s*[:|]\s*|(name|nome|nombre|naam|anschrift|indirizzo|dirección|e-?mail|telefono?|teléfono|telefone)\s+)";
    /// Not where someone lives now, but may work: "Location: Flexible", "Remote (Austin, TX)".
    REMOTE = r"(?i)^(remote|hybrid)\b[ ,(/-]*";
    /// What stands behind "Location:" or before "Germany" and "CA" and is no town.
    NO_TOWN = r"(?i)^(any|anywhere|available|open|willing|flexible|negotiable|confidential|private|various|multiple|on[ -]?site|on request|auf anfrage|sur demande|a convenir|eu|europe|citizen(ship)?|nationality|passport|visa|staatsangehörigkeit|nationalität|nationalité|nacionalidad|nacionalidade|nazionalità|nationaliteit)(\P{L}|$)|(^|\P{L})(marketing|sales|accounts?|accounting|finance|banking|human resources|hr|it|recruiting|operations|logistics|procurement|purchasing|engineering|technology|design|photography|legal|consulting|management|administration|support|services?|nursing|health|healthcare|science|education|vertrieb|einkauf|personalwesen|licen[cs]e|permit|network|name)$";
    /// "Location: Austin, TX", "Woonplaats: Utrecht", also between the other contacts of a line.
    LIVES_AT = r"(?i)(^|[\s|•·,;])((current|present|permanent|home|residential|mailing|postal) )?(address|location|residence|hometown|city( ?[,/] ?state)?|based in|lives in|anschrift|adresse|wohnort|wohnhaft in|standort|domicile|lieu de résidence|ville|dirección|direccion|domicilio|residencia|ciudad|localidad|endereço|morada|cidade|localidade|localização|indirizzo|residenza|città|woonplaats|adres|plaats)\s*:\s*";
    /// Before "location:" or "address:", when it is not where they live: "Preferred location: Berlin".
    ANOTHER = r"(?i)(^|\P{L})(preferred|desired|target|ideal|wanted|work|job|office|company|employer|project|relocation|gewünschter|bevorzugter|e-?mail|web|ip)$";
    /// "Product designer based in Berlin, Germany".
    BASED_IN = r"(?i)\bbased (in|out of) (the )?";
    /// On a line of their own these are as often a degree: "Data Science MS".
    DEGREE = r" (BA|MA|MD|ME|MS|PA)$";
    /// The next label of the same line.
    NEXT_LABEL = r"\s+[\p{L}-]+\s*:.*$";
    /// "Frankfurt am Main", "Rio de Janeiro", "St. Louis", and what is around it. "Open to relocation" is no town.
    NAMES = {
        let word = r"(?:(?:St|Ste|Ft|Mt)\.|D\.C\.|\p{Lu}[\p{L}'’-]*)";
        let small = "(?:(?:de|do|da|del|la|las|los|am|an|der|den|im|upon|of|the|sur|le|les|y|e) )*";
        format!("^{word}(?:,? {small}{word})*")
    };
    BARS = r"\s+\|\s+";
    BARS_OR_DOTS = r"\s+[|·•]\s+";
    ZIP = r"\b([A-Z]{2}) \d{5}(-\d{4})?\b";
    /// "London SE15", "Lagos, Nigeria (open to remote)": what can stand behind a town, besides a whole postal code.
    BEHIND_A_TOWN = r" ([A-Z]{1,2}\d[A-Z\d]?|\([^)]*\))$";
    /// "50667 Köln", "3511 AB Utrecht".
    AFTER_POSTCODE = r"\b\d{4,5} (?:[A-Z]{2} )?(\p{Lu}[\p{L} -]+)$";
    FOUR_DIGITS = r"\d{4}";
    RESUME = r"(?i)^(curr[ií]culumv[ií]tae|r[eé]sum[eé]|cv\b|lebenslauf)";
    /// What is left of a line of contacts, "Madrid, ES".
    TOWN = r"^\p{Lu}[\p{L} .'-]*(, [\p{L} .'-]+)*$";
}

pub(super) fn is_title(text: &str) -> bool {
    TITLE.is_match(text)
}

/// The next web address in a text, from a place on.
fn address_in(text: &str, from: usize) -> Option<Range<usize>> {
    let found = ADDRESS.captures_at(text, from)?;
    Some(
        ["path", "scheme", "bare"]
            .iter()
            .find_map(|name| found.name(name))?
            .range(),
    )
}

fn addresses(text: &str) -> impl Iterator<Item = Range<usize>> {
    std::iter::successors(address_in(text, 0), |last| address_in(text, last.end))
}

fn without_addresses(text: &str, instead: &str) -> String {
    let (mut out, mut from) = (String::new(), 0);
    for found in addresses(text) {
        out = out + &text[from..found.start] + instead;
        from = found.end;
    }
    out + &text[from..]
}

fn is_contact(line: &str) -> bool {
    EMAIL.is_match(line) || CONTACT.is_match(line) || phone_in(line).is_some()
}

fn phone_in(text: &str) -> Option<String> {
    let text = without_addresses(text, " ");
    let mut found = PHONE
        .find_iter(&text)
        .filter(|number| !is_postcode_in(&text, &number.range()))
        .map(|number| number.as_str().trim());
    // Not a day of birth and not "2019 - 2021".
    let digits = |number: &str| number.bytes().filter(u8::is_ascii_digit).count();
    found
        .find(|number| !DAY_OR_YEARS.is_match(number) && digits(number) > 6)
        .map(str::to_owned)
}

/// A person's name: two to five words with capitals, particles aside, and nothing else.
pub(super) fn looks_like_name(line: &str, even_titles: bool) -> bool {
    const PARTICLES: [&str; 14] = [
        "de", "da", "del", "della", "der", "van", "von", "la", "le", "bin", "al", "dos", "du", "y",
    ];
    if HEADLINE_OF_A_RESUME.is_match(line) || length(line) > 50 || !NAME.is_match(line) {
        return false;
    }
    // "Account Executive" is a headline, unless nothing else is a name: "Tom Head".
    if !even_titles && is_title(line) {
        return false;
    }
    let capital = |word: &str| word.starts_with(is_capital);
    line.split(' ').filter(|word| capital(word)).count() >= 2
        && line
            .split(' ')
            .all(|word| capital(word) || PARTICLES.contains(&word.to_lowercase().as_str()))
}

/// "Rachel" over "Thompson": a name set large, a word to a line. With the place of its last word.
fn split_name(top: &[&str]) -> Option<(usize, String)> {
    let word =
        |text: &str| ONE_NAME.is_match(text) && !NOT_NAMES.is_match(text) && !is_place_word(text) && !is_title(text);
    let mut pairs = top
        .windows(2)
        .take(4)
        .enumerate()
        .filter(|(_, pair)| word(pair[0]) && word(pair[1]));
    pairs.find_map(|(at, pair)| {
        let name = pair.join(" ");
        looks_like_name(&name, false).then_some((at + 1, name))
    })
}

#[derive(Debug, Default)]
pub(super) struct Basics {
    pub name: Option<String>,
    pub label: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub url: Option<String>,
    pub place: Option<String>,
    pub profiles: Vec<WebProfile>,
}

static NETWORKS: LazyLock<[(&str, Regex); 4]> = LazyLock::new(|| {
    [
        ("LinkedIn", "linkedin"),
        ("GitHub", "github"),
        ("GitLab", "gitlab"),
        ("Xing", "xing"),
    ]
    .map(|(name, host)| (name, crate::pattern::pattern(&format!(r"(?i){host}\.com/"))))
});

/// "12 Example Street, Austin, TX 78701", "Musterweg 1, 50667 Köln": the town, without the street.
fn town_in(text: &str) -> Option<String> {
    if let Some(town) = town_at_its_code(text) {
        return Some(town);
    }
    let line = BEHIND_A_TOWN.replace(text, "");
    let line = ZIP.replace(&line, "$1");
    let not_a_city = |part: &str| NOT_A_CITY.is_match(part);
    if is_home(&line) {
        let city = line.split(',').next().unwrap_or_default().trim();
        return (!not_a_city(city)).then(|| line.to_string());
    }
    let beside = split_place(&line, not_a_city).map(|place| place.location);
    let behind_the_street = || {
        let (address, region) = line
            .rsplit_once(", ")
            .filter(|(_, last)| is_region_of_north_america(last))?;
        let (street, town) = address.rsplit_once(", ").unwrap_or((address, address));
        let town = behind_the_street(town).filter(|_| is_street(street))?;
        Some(format!("{town}, {region}"))
    };
    beside
        .or_else(behind_the_street)
        .or_else(|| Some(AFTER_POSTCODE.captures(&line)?[1].to_owned()))
}

/// Whether it can be an address: "Austin, TX" and "04107 Leipzig".
fn is_address(text: &str) -> bool {
    text.contains(',') || has_a_code(text)
}

fn has_a_code(text: &str) -> bool {
    coded(&text.split(',').map(str::trim).collect::<Vec<_>>()).is_some()
}

/// The code of the post stands at the town, or at what is around it.
fn town_at_its_code(address: &str) -> Option<String> {
    let parts: Vec<_> = address
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let found = coded(&parts)?;
    // "Mumbai, Maharashtra, India - 400001"
    if is_country(found.beside) {
        let country = found.beside.to_owned();
        let whole = [found.before, &[found.beside]].concat().join(", ");
        return if found.before.is_empty() {
            Some(country)
        } else {
            town_in(&whole)
        };
    }
    let before = found.before.last().copied();
    let town = if is_around(found.beside) {
        format!("{}, {}", behind_the_street(before?)?, found.beside)
    } else {
        // "Noida, Uttar Pradesh 201301", and not "Mill Lane, Leeds LS1 4AB".
        let town = before.filter(|_| found.can_be_a_region).and_then(town_alone);
        match town {
            Some(town) => format!("{town}, {}", found.beside),
            None => behind_the_street(found.beside)?,
        }
    };
    let after = found
        .after
        .into_iter()
        .filter(|part| town_alone(part).is_some() || is_around(part));
    Some([&*town].into_iter().chain(after).collect::<Vec<_>>().join(", "))
}

/// "12 Sunset Blvd Los Angeles": the town, also when no comma says where the street ends.
fn behind_the_street(text: &str) -> Option<String> {
    let words: Vec<_> = text.split(' ').collect();
    let of_street = |at: usize| is_street(words[at]) || words[at].contains(|one: char| one.is_ascii_digit());
    // "12 Sunset Blvd St. Louis"
    let is_saint = |at: usize| words[at] == "St." && at > 0 && of_street(at - 1);
    let end = (0..words.len()).rev().find(|at| of_street(*at) && !is_saint(*at));
    town_alone(text).or_else(|| town_alone(&words[end? + 1..].join(" ")))
}

/// "Utrecht", "Tampa Florida": all of it is the name of a town, and maybe of what is around it.
fn town_alone(text: &str) -> Option<String> {
    let whole = NAMES.find(text).is_some_and(|names| names.end() == text.len());
    let is_other = NOT_A_CITY.is_match(text) || is_title(text) || is_street(text) || NO_TOWN.is_match(text);
    let is_town = whole && length(text) <= 60 && !is_other;
    is_town.then(|| town_apart(text).unwrap_or_else(|| text.to_owned()))
}

/// "Tampa Florida" as "Tampa, Florida", and not "Marketing Germany".
fn town_apart(text: &str) -> Option<String> {
    let apart = with_its_comma(text)?;
    let town = apart.split(',').next().unwrap_or_default();
    (!NO_TOWN.is_match(town) && !matching::names_work(town)).then_some(apart)
}

/// The names at the start of a text, as far as they are a town: "Austin, TX or remote".
fn town_at_the_start(text: &str) -> Option<String> {
    town_alone(NAMES.find(text)?.as_str())
}

/// What stands behind "Location:", when it names a town.
fn labelled_town(line: &str) -> Option<String> {
    let is_theirs = |label: &Match| !ANOTHER.is_match(&line[..label.start()]);
    LIVES_AT.find_iter(line).filter(is_theirs).find_map(|label| {
        let part = first_part(&line[label.end()..])?;
        let part = REMOTE.replace(&part, "").trim_end_matches(')').to_owned();
        let at_the_start = || town_at_the_start(&part).filter(|town| is_home(town));
        town_in(&part).or_else(|| town_alone(&part)).or_else(at_the_start)
    })
}

/// "Product designer based in Berlin", and not "at a bakery based in Berlin".
fn town_based_in(line: &str) -> Option<String> {
    let based = BASED_IN.find(line)?;
    let before = line[..based.start()].trim_end_matches([',', ' ']);
    let last_word = before.rsplit(' ').next().unwrap_or_default();
    let is_theirs = last_word.is_empty() || last_word.ends_with(['|', '•', '·']) || is_title(last_word);
    town_at_the_start(&first_part(&line[based.end()..]).filter(|_| is_theirs)?)
}

/// Up to the next contact or label of a line.
fn first_part(rest: &str) -> Option<String> {
    let parts = parts_of(&NEXT_LABEL.replace(rest, ""));
    parts.into_iter().find(|part| !part.is_empty())
}

/// What stands between the contacts of a line.
fn parts_of(line: &str) -> Vec<String> {
    let line = without_addresses(&EMAIL.replace(line, " | "), " | ");
    let line = PHONE.replace_all(&line, |number: &Captures| {
        let found = number.get(0).expect("all of it");
        if is_postcode_in(&line, &found.range()) {
            found.as_str().to_owned()
        } else {
            " | ".to_owned()
        }
    });
    line.split(['|', '•', '·', '/'])
        .map(|part| {
            BEHIND_A_TOWN
                .replace(part.trim(), "")
                .trim_end_matches([',', ' '])
                .to_owned()
        })
        .collect()
}

/// From the lines at the top, and the email from all of them.
pub(super) fn basics_of(header: &[&str], all: &str) -> Basics {
    // Further down it can be the address of an employer or a referee.
    let near_the_top = &header[..header.len().min(15)];
    // "Zofia Wójcik | Backend Engineer | London" on one line.
    let top: Vec<&str> = header
        .iter()
        .flat_map(|labelled| {
            // "Location: Austin, TX" says nothing else, up to a bar.
            if LIVES_AT.find(labelled).is_some_and(|label| label.start() == 0) && !is_contact(labelled) {
                return BARS.split(labelled).skip(1).collect();
            }
            let line = &labelled[CALLED.find(labelled).map_or(0, |called| called.end())..];
            let parts: Vec<_> = BARS.split(line).collect();
            if looks_like_name(parts[0], false) {
                return parts;
            }
            // "Product Designer · Berlin, Germany" is what and where.
            let parts: Vec<_> = BARS_OR_DOTS.split(line).collect();
            match parts[..] {
                [title, town] if is_title(title) && is_place(town) => parts,
                _ => vec![line],
            }
        })
        .collect();
    let whole = |even_titles| {
        let at = top.iter().position(|line| looks_like_name(line, even_titles))?;
        Some((at, top[at].to_owned()))
    };
    let named = whole(false).or_else(|| split_name(&top)).or_else(|| whole(true));
    let under = named.as_ref().map_or(&[][..], |(at, _)| &top[at + 1..]);
    let name = named.as_ref().map(|(_, name)| name.as_str());
    // "Robin Beispiel CA" is an accountant and not in California, and "Tom Holland" is not in the Netherlands.
    let first = top.iter().find(|line| !HEADLINE_OF_A_RESUME.is_match(line));
    let apart = |text: &str| {
        let is_name =
            name.is_none_or(|name| text.starts_with(name)) || first.is_some_and(|first| first.starts_with(text));
        town_apart(text).filter(|_| !is_name)
    };
    // On a line of its own, and not beside the contacts.
    let apart_alone = |text: &str| apart(text).filter(|_| !DEGREE.is_match(text));
    let is_where = |line: &str| is_address(line) && town_in(line).is_some() || apart_alone(line).is_some();
    let is_label = |line: &&&str| {
        !is_contact(line)
            && BASED_IN.find(line).is_none_or(|based| based.start() > 0)
            && !NOT_NAMES.is_match(line)
            // "Zurich, CH" under the name is where, not what.
            && (is_title(line) || !is_where(line))
            && length(line) <= 80
            && !FOUR_DIGITS.is_match(line)
            && !RESUME.is_match(&line.replace(char::is_whitespace, ""))
    };
    let label = under.iter().find(is_label).copied();

    let without_emails: Vec<_> = top.iter().map(|line| EMAIL.replace(line, " ")).collect();
    let text = without_emails.join(" ");
    let written = |found: Range<usize>| with_scheme(&text[found]);
    let urls: Vec<_> = addresses(&text).map(written).collect();
    // Beside the contacts, or a place on a line of its own.
    let beside = || {
        let mut parts = top
            .iter()
            .filter(|line| is_contact(line))
            .flat_map(|line| parts_of(line));
        parts.find_map(|part| {
            if has_a_code(&part) {
                return town_in(&part);
            }
            if let Some(town) = town_based_in(&part) {
                return Some(town);
            }
            let is_town = TOWN.is_match(&part) && !is_title(&part) && length(&part) <= 60;
            is_town.then(|| apart(&part).unwrap_or(part))
        })
    };
    let alone = || {
        top.iter()
            .filter(|line| Some(**line) != name && Some(**line) != label && town_based_in(line).is_none())
            .flat_map(|line| parts_of(line))
            .filter(|part| !is_title(part))
            .collect::<Vec<_>>()
    };
    // What is sure goes first. "Berlin Germany" is a guess.
    let place = || {
        let labelled = near_the_top.iter().find_map(|line| labelled_town(line));
        labelled
            .or_else(beside)
            .or_else(|| {
                alone()
                    .iter()
                    .filter(|part| is_address(part))
                    .find_map(|part| town_in(part))
            })
            .or_else(|| near_the_top.iter().find_map(|line| town_based_in(line)))
            .or_else(|| alone().iter().find_map(|part| apart_alone(part)))
    };
    let profiles = NETWORKS.iter().filter_map(|(network, host)| {
        let url = urls.iter().find(|url| host.is_match(url))?.clone();
        Some(WebProfile {
            network: (*network).to_owned(),
            url,
        })
    });
    Basics {
        email: EMAIL.find(all).map(|email| email.as_str().to_owned()),
        phone: phone_in(&without_emails.join(" | ")),
        url: urls
            .iter()
            .find(|url| !NETWORKS.iter().any(|(_, host)| host.is_match(url)))
            .cloned(),
        place: place(),
        profiles: profiles.collect(),
        label: label.map(str::to_owned),
        name: name.map(str::to_owned),
    }
}

pub(super) fn with_scheme(address: &str) -> String {
    if HTTP.is_match(address) {
        address.to_owned()
    } else {
        format!("https://{address}")
    }
}
