//! The numbers a text states, in digits or in words, so that the same number is the same however it is written.

use crate::letters::is_letter;
use crate::pattern::patterns;
use crate::words::is_solid;
use regex::Captures;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bound {
    /// "50+", "over 50".
    AtLeast,
    Exactly,
    /// "up to 50", "almost 50".
    AtMost,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Amount {
    pub text: String,
    /// With its unit: "1900", "40%", "$1200000", "2x", "dozens".
    pub value: String,
    pub bound: Bound,
}

const MORE: &str = "over|more than|at least|above|exceed(?:ing|ed|s)?|upwards of|über|mehr als|mindestens";
const LESS: &str = "up to|nearly|almost|under|below|less than|fewer than|bis zu|fast|knapp|unter|weniger als";

patterns! {
    DOUBLE = r"(?i)\b(?:doubl(?:e|ed|es|ing)|twice|twofold|verdoppel\p{L}*|doppelt\p{L}*)(\P{L}|$)";
    TRIPLE = r"(?i)\b(?:tripl(?:e|ed|es|ing)|threefold|verdreifach\p{L}*|dreifach\p{L}*)(\P{L}|$)";
    HALF = r"(?i)\b(?:half|halved|halves|halving|halbier\p{L}*|hälfte)(\P{L}|$)";
    /// "a hundred".
    ONE = r"(?i)\ba(\s(?:hundred|thousand|million|billion|dozen)\b)";
    /// A dozen is a number by itself.
    ONE_DOZEN = r"(?i)1(\sdozen\b)";
    WORD = r"\p{L}+(?:-\p{L}+)?";
    BEFORE = format!(
        r"(?i)(?:(?:^|\P{{L}})(?:(?<more>{MORE})\s+(?:(?<less>{LESS})\s+)?|(?<only_less>{LESS})\s+))?(?<currency>[$€£]|\b(?:usd|eur|gbp)\b)?\s?$"
    );
    DIGITS = r"^\d+(?:[.,'’]\d+)*";
    THOUSANDS = r"^\d{1,3}(?:[.,'’]\d{3})+$";
    /// Amounts without a number, which have to be there in the same words.
    LOOSE = r"(?ix)\b(?:
        (?<many>dozens|hundreds|thousands|millions|billions|dutzende|hunderte|tausende|\w+fold
            |(?:a|one|two|three|ein|zwei|drei)[\s-](?:thirds?|drittel|viertel))(?:[^\w-]|$)
        |(?<quarters>(?:a|one|two|three|ein|zwei|drei)[\s-]quarters?)\ of)";
}

/// "seventeen", "forty", "dutzend". Not "one", because "one of the" says no number.
fn number_of(word: &str) -> Option<u32> {
    const UNITS: [&str; 2] = [
        "- two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen \
         eighteen nineteen",
        "- zwei drei vier fünf sechs sieben acht neun zehn elf zwölf dreizehn vierzehn fünfzehn sechzehn siebzehn \
         achtzehn neunzehn",
    ];
    const TENS: [&str; 2] = [
        "twenty thirty forty fifty sixty seventy eighty ninety",
        "zwanzig dreißig vierzig fünfzig sechzig siebzig achtzig neunzig",
    ];
    if matches!(word, "dozen" | "dutzend") {
        return Some(12);
    }
    let place = |lists: [&str; 2]| {
        let mut lists = lists.into_iter();
        lists.find_map(|list| list.split(' ').position(|one| one == word))
    };
    let number = place(UNITS)
        .map(|at| at + 1)
        .or_else(|| place(TENS).map(|at| (at + 2) * 10))?;
    u32::try_from(number).ok()
}

/// "twenty-five" as "25", and a word that is no number as it was.
fn in_digits(found: &Captures) -> String {
    let word = found[0].to_lowercase();
    let (one, other) = word
        .split_once('-')
        .map_or((word.as_str(), None), |(one, other)| (one, Some(other)));
    let more = other.map(|other| if other == "one" { Some(1) } else { number_of(other) });
    match (number_of(one), other.zip(more)) {
        (None, _) => found[0].to_owned(),
        (Some(value), None) => value.to_string(),
        (Some(value), Some((_, Some(more)))) if value >= 20 && more < 10 => (value + more).to_string(),
        (Some(value), Some((_, Some(more)))) => format!("{value} {more}"),
        (Some(value), Some((other, None))) => format!("{value}-{other}"),
    }
}

/// "1,900", "1.900" and "1900" are one number, and so are "3,7" and "3.7".
fn plain(digits: &str) -> String {
    if THOUSANDS.is_match(digits) {
        digits.replace(['.', ',', '\'', '’'], "")
    } else {
        digits.replace([',', '\'', '’'], ".")
    }
}

/// The letters that a text begins with, after a space or a hyphen, when they are a word that means something here.
fn word_after<T>(text: &str, meaning: impl Fn(&str) -> Option<T>) -> Option<(T, usize)> {
    let start = usize::from(text.starts_with(|one: char| one == '-' || one.is_ascii_whitespace()));
    let word = &text[start..];
    let word = match word.chars().next()? {
        sign @ ('%' | '$' | '€' | '£') if !word[sign.len_utf8()..].starts_with(is_letter) => {
            &word[..sign.len_utf8()]
        }
        _ => &word[..word.find(|one| !is_letter(one)).unwrap_or(word.len())],
    };
    Some((meaning(&word.to_lowercase())?, start + word.len()))
}

fn scale_of(word: &str) -> Option<f64> {
    Some(match word {
        "hundred" | "hundert" => 1e2,
        "k" | "thousand" | "tausend" | "tsd" => 1e3,
        "m" | "mm" | "mio" | "mn" | "million" | "millions" | "millionen" => 1e6,
        "b" | "bn" | "mrd" | "billion" | "billions" | "milliarde" | "milliarden" => 1e9,
        _ => return None,
    })
}

/// What stands before the number and what after it: "$", "%".
fn unit_of(word: &str) -> Option<(&'static str, &'static str)> {
    Some(match word {
        "$" | "usd" | "dollar" | "dollars" => ("$", ""),
        "€" | "eur" | "euro" | "euros" => ("€", ""),
        "£" | "gbp" | "pound" | "pounds" => ("£", ""),
        "%" | "percent" | "percentage" | "pct" | "prozent" => ("", "%"),
        "x" => ("", "x"),
        _ => return None,
    })
}

/// Every number a text states.
pub(crate) fn amounts_of(text: &str) -> Vec<Amount> {
    let written = DOUBLE.replace_all(text, " 2x $1");
    let written = TRIPLE.replace_all(&written, " 3x $1");
    let written = HALF.replace_all(&written, " 0.5x $1");
    let written = ONE.replace_all(&written, "1$1");
    let written = ONE_DOZEN.replace_all(&written, "$1");
    let written = WORD.replace_all(&written, in_digits);
    let mut found = Vec::new();
    let mut read = 0;
    while let Some(start) = next_number(&written, read) {
        let (amount, end) = amount_at(&written, read, start);
        found.push(amount);
        read = end;
    }
    found.extend(LOOSE.captures_iter(text).filter_map(|words| {
        let words = words.name("many").or(words.name("quarters"))?.as_str();
        Some(Amount {
            text: words.into(),
            value: words.to_lowercase(),
            bound: Bound::Exactly,
        })
    }));
    found
}

/// Where the next number begins. The 3 of "S3" is none.
fn next_number(text: &str, from: usize) -> Option<usize> {
    let mut digits = text[from..]
        .match_indices(|one: char| one.is_ascii_digit())
        .map(|(at, _)| from + at);
    digits.find(|at| !text[..*at].ends_with(is_solid))
}

/// The amount whose digits begin at `start`, and where it ends. What belongs to it does not reach back over `from`.
fn amount_at(text: &str, from: usize, start: usize) -> (Amount, usize) {
    let mut end = start + DIGITS.find(&text[start..]).map_or(1, |digits| digits.len());
    let digits = plain(&text[start..end]);
    let mut value = digits.parse::<f64>().map_or(digits, |number| number.to_string());
    if let Some((scale, length)) = word_after(&text[end..], scale_of) {
        value = value
            .parse::<f64>()
            .map_or(value, |number| ((number * scale * 100.0).round() / 100.0).to_string());
        end += length;
        end += usize::from(text[end..].starts_with('.'));
    }
    let mut at_least = false;
    let plus = |end: usize, spaced: bool| {
        let rest = &text[end..];
        let after = if spaced {
            rest.strip_prefix(|one: char| one.is_whitespace()).unwrap_or(rest)
        } else {
            rest
        };
        after.strip_prefix('+').map(|rest| text.len() - rest.len())
    };
    if let Some(after) = plus(end, true) {
        (at_least, end) = (true, after);
    }
    let before = BEFORE.captures(&text[from..start]);
    let part = |name| before.as_ref().and_then(|parts| parts.name(name));
    let mut unit = part("currency").and_then(|unit| unit_of(&unit.as_str().to_lowercase()));
    if let Some((after, length)) = word_after(&text[end..], unit_of) {
        unit = unit.or(Some(after));
        end += length;
    }
    if let Some(after) = plus(end, false) {
        (at_least, end) = (true, after);
    }
    let bound = match (
        at_least || part("more").is_some(),
        part("less").or(part("only_less")).is_some(),
    ) {
        (true, _) => Bound::AtLeast,
        (false, true) => Bound::AtMost,
        (false, false) => Bound::Exactly,
    };
    let first = ["more", "only_less", "currency"]
        .into_iter()
        .find_map(part)
        .map_or(start, |first| from + first.start());
    let (before, after) = unit.unwrap_or_default();
    (
        Amount {
            text: text[first..end].to_owned(),
            value: format!("{before}{value}{after}"),
            bound,
        },
        end,
    )
}
