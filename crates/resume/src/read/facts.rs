//! What a resume says about its owner, read by rules. Each is a suggestion for the person to check, so a rule that is not
//! sure says nothing.

use super::dates::{dates, from_then_on};
use super::linkedin::from_linkedin;
use super::postcodes::is_postcode_in;
use super::said::is_role;
use super::sections::heading_of;
use super::{LONGEST_LINE, MOST_CHARACTERS, PdfText, cut};
use crate::document::length;
use crate::letters::{is_capital, is_letter};
use crate::pattern::patterns;
use contract::{Suggestions, is_blank};
use url::Url;

const PARTICLES: [&str; 14] = [
    "van", "von", "de", "da", "di", "del", "della", "der", "den", "la", "le", "bin", "al", "el",
];
const MOST_LINKS: usize = 200;

patterns! {
    /// Two years side by side have as many digits as a phone number.
    PERIOD = {
        let date = r"(?:\d{1,2}[/.])?(?:19|20)\d{2}";
        format!(r"(?i){date}\s*(?:-|–|—|to|bis)\s*{date}")
    };
    ROLE = r"(?i)\b(engineer|developer|programmer|architect|scientist|analyst|designer|researcher|manager|director|lead|head|officer|administrator|consultant|specialist|coordinator|assistant|associate|accountant|auditor|bookkeeper|controller|recruiter|nurse|physician|therapist|pharmacist|technician|mechanic|electrician|operator|driver|teacher|lecturer|tutor|professor|writer|editor|journalist|translator|marketer|strategist|planner|representative|clerk|cashier|supervisor|chef|cook|barista|intern|paralegal|lawyer|attorney|counsel|entwickler(?:in)?|ingenieur(?:in)?|berater(?:in)?|leiter(?:in)?)\b";
    HEADING = r"(?i)\b(resume|résumé|curr[ií]culum|v[ií]tae|cv|lebenslauf|profile|summary|objective|experience|education|skills|contact|projects|about|page)\b";
    ADDRESS = r"(?i)\b(?:https?://)?[\w-]+(?:\.[\w-]+)+/?[^\s|,;()]*";
    EMAIL = r"[\w.%+-]+@[\w-]+(?:\.[\w-]+)+";
    PHONE = r"\+?\(?\d[\d\s().\-/]{6,18}\d";
    LINKEDIN = r"(?i)linkedin\.com/in/";
    GITHUB = r"(?i)github\.com/[\w-]+/?$";
    NOT_OWN = r"(?i)linkedin\.com|github\.com|google\.com|mailto";
    BESIDE_TITLE = r"\s[|–—·•-]\s|,|\(|\t| at | bei ";
    WITH_SCHEME = r"(?i)^https?://";
    /// "Name: Dana Whitlock", "Naam: Jolijn Terwisscha".
    CALLED = r"(?i)^(full name|name|nom|nome|nombre|naam)\s*:\s*";
    WHOLE_EMAIL = r"^[^\s@]+@[^\s@]+\.[^\s@.]+$";
    HOST = r"(?i)^[^.].*\.[a-z\d-]{2,}$";
}

fn is_email(text: &str) -> bool {
    length(text) <= 254 && WHOLE_EMAIL.is_match(text)
}

/// "linkedin.com/in/jane" as a whole address, or None when it is none, or not on the site it should be on.
fn web_address(typed: &str, home: Option<&str>) -> Option<String> {
    let typed = typed.trim();
    let address = if WITH_SCHEME.is_match(typed) {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    if length(&address) > 300 || address.contains(char::is_whitespace) {
        return None;
    }
    let url = Url::parse(&address).ok()?;
    let host = url
        .host_str()
        .filter(|host| url.username().is_empty() && HOST.is_match(host))?;
    let alone = url.path() == "/";
    let is_home = |home: &str| {
        host.strip_suffix(home)
            .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
    };
    if home.is_some_and(|home| alone || !is_home(home)) {
        return None;
    }
    let whole = url.as_str();
    Some(whole.strip_suffix('/').filter(|_| alone).unwrap_or(whole).to_owned())
}

pub fn facts_of(read: &PdfText) -> Suggestions {
    let to_read = |line: &str| clean_line(cut(line, LONGEST_LINE));
    let text = cut(&read.text, MOST_CHARACTERS);
    let lines: Vec<_> = text.split('\n').map(to_read).filter(|line| !line.is_empty()).collect();
    let links: Vec<_> = read.links.iter().take(MOST_LINKS).map(|link| to_read(link)).collect();
    // Contact details stand at the top. Further down, numbers and addresses belong to employers and referees.
    let top = &lines[..lines.len().min(15)];
    let together = top.join(" ");
    let written = ADDRESS.find_iter(&together).map(|address| address.as_str());
    // One that ends in a hyphen goes on in the next line.
    let written = written.filter(|address| !address.ends_with(['-', '_']));
    let addresses: Vec<_> = links.iter().map(String::as_str).chain(written).collect();
    let on = |pattern: &regex::Regex, home| {
        let mut there = addresses.iter().filter(|address| pattern.is_match(address));
        there.find_map(|address| web_address(address.trim_end_matches(['.', ',', ';']), Some(home)))
    };
    // LinkedIn's own PDF starts with a list of skills, and "Design Systems" is written like a name.
    let theirs = from_linkedin(&lines.iter().map(String::as_str).collect::<Vec<_>>()).map(|parts| parts.basics);
    let profile = || web_address(&theirs.as_ref()?.profiles.first()?.url, Some("linkedin.com"));
    let name = match &theirs {
        Some(theirs) => name_in(theirs.name.as_slice()),
        None => name_in(&lines[..lines.len().min(6)]),
    };
    let (first_name, last_name) = name.unzip();
    Suggestions {
        first_name,
        last_name,
        email: email_in(&together, &links),
        phone: phone_in(top, &links),
        linkedin: on(&LINKEDIN, "linkedin.com").or_else(profile),
        github: on(&GITHUB, "github.com"),
        website: links.iter().find_map(|link| own_site(link)),
        titles: Some(titles_in(&lines)).filter(|titles| !titles.is_empty()),
    }
}

/// Not as a document is cleaned: a letter without a name leaves no gap in its word.
fn clean_line(line: &str) -> String {
    let unseen = |one: char| {
        one.is_control() && !is_blank(one)
            || matches!(one, '\u{b}' | '\u{c}' | '\u{200b}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let seen = line.replace(unseen, "");
    let words: Vec<_> = seen.split(is_blank).filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

/// What comes after the scheme of the links that have it, such as "mailto:".
fn linked<'a>(links: &'a [String], scheme: &str) -> impl Iterator<Item = &'a str> {
    links.iter().filter_map(move |link| {
        let (start, rest) = link.split_at_checked(scheme.len())?;
        start.eq_ignore_ascii_case(scheme).then_some(rest)
    })
}

/// A link at the very end of a domain is someone's own page. A longer one is more likely a project or an employer.
fn own_site(link: &str) -> Option<String> {
    let is_own = WITH_SCHEME.is_match(link) && !NOT_OWN.is_match(link);
    let address = web_address(link, None).filter(|_| is_own)?;
    let path = Url::parse(&address).ok()?.path().len();
    (path <= 1).then_some(address)
}

fn email_in(top: &str, links: &[String]) -> Option<String> {
    let written = EMAIL.find_iter(top).map(|email| email.as_str());
    let linked = linked(links, "mailto:").map(|link| link.split('?').next().unwrap_or_default());
    written.chain(linked).find(|email| is_email(email)).map(str::to_owned)
}

fn phone_in(top: &[String], links: &[String]) -> Option<String> {
    let without_period: Vec<_> = top.iter().map(|line| PERIOD.replace(line, " ")).collect();
    let written = without_period
        .iter()
        .flat_map(|line| {
            PHONE
                .find_iter(line)
                .filter(|number| !is_postcode_in(line, &number.range()))
        })
        .map(|number| number.as_str());
    let digits = |number: &str| number.bytes().filter(u8::is_ascii_digit).count();
    let mut numbers = written.chain(linked(links, "tel:")).map(str::trim);
    numbers
        .find(|number| (9..=15).contains(&digits(number)))
        .map(str::to_owned)
}

fn is_particle(word: &str) -> bool {
    PARTICLES.contains(&word.to_lowercase().as_str())
}

/// The first name, and the last with its particle.
fn name_in(lines: &[String]) -> Option<(String, String)> {
    let is_written = |word: &str| {
        let mut letters = word.chars();
        letters.next().is_some_and(is_capital) && letters.all(|one| is_letter(one) || ".'’-".contains(one))
    };
    lines.iter().find_map(|line| {
        let line = CALLED.replace(line, "");
        let name = line.split(['|', ',', '•', '·']).next()?.trim();
        let words: Vec<_> = name.split(' ').collect();
        let fits = (2..=5).contains(&words.len())
            && !ROLE.is_match(name)
            && !HEADING.is_match(name)
            && heading_of(name).is_none()
            && words
                .iter()
                .all(|word| length(word) < 30 && (is_written(word) || is_particle(word)));
        if !fits {
            return None;
        }
        let capitals = name == name.to_uppercase();
        let words: Vec<_> = words
            .into_iter()
            .map(|word| if capitals { capitalized(word) } else { word.to_owned() })
            .collect();
        let particle = (1..words.len()).find(|at| is_particle(&words[*at]));
        let (first, last) = words.split_at(particle.unwrap_or(words.len() - 1));
        Some((first.join(" "), last.join(" ")))
    })
}

/// "O'NEILL-SMITH" as "O'Neill-Smith".
fn capitalized(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for letter in word.to_lowercase().chars() {
        if out.is_empty() || out.ends_with(['-', '\'', '’']) {
            out.extend(letter.to_uppercase());
        } else {
            out.push(letter);
        }
    }
    out
}

fn is_listed(line: &str) -> bool {
    line.starts_with(['•', '·', '-', '–', '*'])
}

/// The titles beside dates, newest first as resumes have them, or else the one under the name.
fn titles_in(lines: &[String]) -> Vec<String> {
    let mut titles: Vec<String> = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some(dates) = dates(line).or_else(|| from_then_on(line)).filter(|_| !is_listed(line)) else {
            continue;
        };
        let near = [at.checked_sub(1), Some(at + 1)]
            .into_iter()
            .flatten()
            .filter_map(|at| lines.get(at));
        let title = [dates.before, dates.after]
            .into_iter()
            .chain(near.map(String::as_str))
            .find_map(title_of);
        titles.extend(title.filter(|title| titles.iter().all(|other| other.to_lowercase() != title.to_lowercase())));
        if titles.len() == 3 {
            break;
        }
    }
    if titles.is_empty() {
        // "Baker Street 12" is where they live.
        let is_number = |one: char| one.is_ascii_digit();
        let is_street = |title: &String| title.starts_with(is_number) || title.ends_with(is_number);
        let mut under_the_name = lines.iter().skip(1).take(3).filter_map(|line| title_of(line));
        titles.extend(under_the_name.find(|title| !is_street(title)));
    }
    titles
}

fn title_of(line: &str) -> Option<String> {
    let ends = |one: char| one.is_whitespace() || "|–—·•:-".contains(one);
    let mut parts = BESIDE_TITLE.split(line).map(|part| part.trim().trim_end_matches(ends));
    // "example.dev" is no developer.
    let is_address = |part: &str| !part.contains(' ') && part.contains(['.', '@']);
    let title = parts
        .find(|part| is_role(part) && !is_address(part))
        .filter(|_| !is_listed(line))?;
    let fits = (4..=60).contains(&length(title)) && title.split(' ').count() <= 6 && !title.ends_with(['.', '!', '?']);
    fits.then(|| title.to_owned())
}
