//! From a text to words that can be compared: small letters, no accents, one form for one and many, for a woman and a man.

use std::collections::HashMap;
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// A word where it stands in a text.
#[derive(Debug, Clone)]
pub struct Word<'a> {
    /// As it is written. Empty when another word before it says it already: see [`spelled_alike`].
    pub text: &'a str,
    /// In small letters and without accents.
    pub plain: String,
    /// What stands between the word before and this one.
    pub gap: &'a str,
    /// Where it begins in the text.
    start: usize,
}

impl Word<'_> {
    /// Where the word before it ends in the text.
    pub fn end_of_the_one_before(&self) -> usize {
        self.start - self.gap.len()
    }

    /// Names such as "Go" and "R" count in a sentence only when they are written as names, and not as in "R&D".
    pub fn has_capital(&self) -> bool {
        self.text.chars().next().is_some_and(char::is_uppercase)
    }
}

pub fn plain(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut plain = String::with_capacity(text.len());
    for letter in text.nfd().filter(|letter| !is_combining_mark(*letter)) {
        match letter {
            'ß' => plain.push_str("ss"),
            'œ' | 'Œ' => plain.push_str("oe"),
            'æ' | 'Æ' => plain.push_str("ae"),
            'ø' | 'Ø' => plain.push('o'),
            'ł' | 'Ł' => plain.push('l'),
            _ => plain.extend(letter.to_lowercase()),
        }
    }
    plain
}

/// The words of a text. "C++", "C#", "R&D", "Node.js" and ".NET" are one word each.
pub fn words(text: &str) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    let mut gap_from = 0;
    let mut at = 0;
    while let Some(first) = text[at..].chars().next() {
        let end = if first.is_alphanumeric() {
            at + length_of_word(&text[at..])
        } else if starts_with_word(&text[at..], ".net") {
            at + ".net".len()
        } else {
            at += first.len_utf8();
            continue;
        };
        let word = &text[at..end];
        words.push(Word {
            text: word,
            plain: match word.contains('.') {
                true => plain(word).replace(".net", "dotnet").replace(".js", "js"),
                false => plain(word),
            },
            gap: &text[gap_from..at],
            start: at,
        });
        (at, gap_from) = (end, end);
    }
    words
}

/// Whether a text begins with this ending in any case, and the word ends there.
fn starts_with_word(text: &str, ending: &str) -> bool {
    text.get(..ending.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(ending))
        && !text[ending.len()..].starts_with(char::is_alphanumeric)
}

fn length_of_word(text: &str) -> usize {
    let run = |from: usize| {
        let letters = text[from..].chars().take_while(|letter| letter.is_alphanumeric());
        letters.map(char::len_utf8).sum::<usize>()
    };
    let mut end = run(0);
    if text[end..].starts_with('&') && end <= 2 && (1..=2).contains(&run(end + 1)) {
        end += 1 + run(end + 1);
    }
    if starts_with_word(&text[end..], ".js") {
        end += ".js".len();
    }
    end + text[end..].bytes().take_while(|sign| b"+#".contains(sign)).count()
}

/// Many become one. Tried in order, each with the shortest word it holds for.
const MANY: [(&str, &str, usize); 7] = [
    ("ies", "y", 5),
    ("ches", "ch", 6),
    ("shes", "sh", 6),
    ("sses", "ss", 6),
    ("xes", "x", 5),
    ("ores", "or", 7),
    ("s", "", 4),
];

/// "Entwicklerin", "vendeuse" and "enfermera" become the words for a man, as most titles give them.
const WOMEN: [(&str, &str, usize); 56] = [
    ("ttrice", "ttore", 8),
    ("enditrice", "enditore", 10),
    ("ercatrice", "ercatore", 10),
    ("euse", "eur", 6),
    ("eure", "eur", 8),
    ("trice", "teur", 7),
    ("iere", "ier", 6),
    ("ere", "er", 8),
    ("ienne", "ien", 7),
    ("effe", "ef", 6),
    ("eurin", "eur", 7),
    ("erin", "er", 6),
    ("istin", "ist", 7),
    ("orin", "or", 7),
    ("antin", "ant", 7),
    ("entin", "ent", 7),
    ("ystin", "yst", 8),
    ("ektin", "ekt", 8),
    ("eutin", "eut", 8),
    ("wirtin", "wirt", 8),
    ("orandin", "orand", 9),
    ("ogin", "oge", 7),
    ("opadin", "opade", 8),
    ("otin", "ot", 7),
    ("grafin", "graf", 8),
    ("onomin", "onom", 7),
    ("etarin", "etar", 9),
    ("otarin", "otar", 7),
    ("ante", "ant", 6),
    ("ente", "ent", 6),
    ("ee", "e", 5),
    ("iera", "ier", 6),
    ("eira", "eiro", 6),
    ("era", "ero", 6),
    ("ora", "or", 6),
    ("iva", "ivo", 6),
    ("ica", "ico", 6),
    ("ada", "ado", 6),
    ("aria", "ario", 7),
    ("iale", "ial", 7),
    ("icale", "ical", 7),
    ("erale", "eral", 7),
    ("nelle", "nel", 8),
    ("avocate", "avocat", 7),
    ("ologa", "ologo", 7),
    ("ografa", "ografo", 8),
    ("estra", "estro", 7),
    ("itecta", "itecto", 9),
    ("iteta", "iteto", 8),
    ("itetta", "itetto", 9),
    ("vvocata", "vvocato", 8),
    ("iegata", "iegato", 9),
    ("mmessa", "mmesso", 8),
    ("ddetta", "ddetto", 7),
    ("cuoca", "cuoco", 5),
    ("ienta", "ient", 9),
];

/// The form in which a word of a title is compared. It need not be a word, as long as it is the same for all its forms.
pub fn root(plain: &str) -> String {
    let is_many = plain.ends_with('s') && !["ss", "us", "is"].iter().any(|end| plain.ends_with(end));
    let mut root = plain.to_owned();
    if is_many {
        change(&mut root, &MANY);
    }
    if root.ends_with(['a', 'e', 'f', 'n']) {
        change(&mut root, &WOMEN);
    }
    root
}

fn change(word: &mut String, endings: &[(&str, &str, usize)]) {
    let fits = |(ending, _, shortest): &&(&str, &str, usize)| word.len() >= *shortest && word.ends_with(ending);
    if let Some((ending, becomes, _)) = endings.iter().find(fits) {
        word.truncate(word.len() - ending.len());
        word.push_str(becomes);
    }
}

/// Words for a woman with another vowel than the one for a man.
const WOMEN_OF_THEIR_OWN: [(&str, &str); 5] = [
    ("kochin", "koch"),
    ("arztin", "arzt"),
    ("anwaltin", "anwalt"),
    ("kauffrau", "kaufmann"),
    ("fachfrau", "fachmann"),
];

/// A title in the form for a man, when it has the one for a woman: "Projektleiter" for "Projektleiterin". Most ads have only
/// this one in their title, with "(m/w/d)" or "H/F" behind it, and a search by words finds no other.
pub fn as_most_ads_say(title: &str) -> Option<String> {
    let words = words(title);
    let mut said = String::with_capacity(title.len());
    let mut end = 0;
    for word in &words {
        said.push_str(word.gap);
        said.push_str(&for_a_man(word).unwrap_or_else(|| word.text.to_owned()));
        end += word.gap.len() + word.text.len();
    }
    said.push_str(&title[end..]);
    (said != title).then_some(said)
}

fn for_a_man(word: &Word) -> Option<String> {
    let letters: Vec<char> = word.text.chars().collect();
    if letters.len() != word.plain.chars().count() {
        return None;
    }
    let of_their_own = WOMEN_OF_THEIR_OWN
        .iter()
        .map(|(ending, becomes)| (*ending, *becomes, 0));
    let usual = WOMEN.iter().copied();
    let (ending, becomes, _) = of_their_own
        .chain(usual)
        .find(|(ending, _, shortest)| word.plain.len() >= *shortest && word.plain.ends_with(ending))?;
    // "Chargée" and "Employée" are for a woman, and "trainee" is not.
    if ending == "ee" && !word.text.ends_with("ée") {
        return None;
    }
    // Letters that stay keep their accents, as in "Técnica" and "Chargée", but "Infirmière" loses its own.
    let is_same = |(one, other): &(char, char)| one == other;
    let stay = ending.chars().zip(becomes.chars()).take_while(is_same).count();
    let stay = if ending.len() == becomes.len() || ending == "ee" {
        stay
    } else {
        0
    };
    let kept: String = letters[..letters.len() - ending.len() + stay].iter().collect();
    Some(match kept.is_empty() && word.has_capital() {
        true => becomes[..1].to_uppercase() + &becomes[1..],
        false => kept + &becomes[stay..],
    })
}

/// The form in which a word of a sentence is compared, so that "invoicing" finds "invoices", and "speech therapy" a "speech
/// therapist". Who is a "backend engineer" does "backend development".
pub fn stem(plain: &str) -> String {
    const ENDINGS: [&str; 14] = [
        "ization", "isation", "ation", "ement", "ment", "ings", "ing", "ers", "er", "ed", "ion", "ist", "e", "y",
    ];
    let one = root(plain);
    let mut stems = ENDINGS.iter().filter_map(|ending| one.strip_suffix(ending));
    let stem = stems.find(|stem| stem.len() >= 4).unwrap_or(&one);
    match stem {
        "develop" | "programm" | "engineer" => "engine".to_owned(),
        // Who runs a production makes no plans for a product.
        "product" => one,
        _ => stem.to_owned(),
    }
}

/// The lines of a word list that say something.
pub fn lines(list: &'static str) -> impl Iterator<Item = &'static str> {
    list.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
}

/// The entries of a line, between commas.
pub fn entries(line: &str) -> impl Iterator<Item = &str> {
    line.split(',').map(str::trim).filter(|entry| !entry.is_empty())
}

/// Phrases of one word or more, each with what it means, to be found where they stand in a text.
#[derive(Debug, Clone)]
pub struct Phrases<T>(HashMap<String, Vec<(Vec<String>, T)>>);

impl<T> Default for Phrases<T> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<T> Phrases<T> {
    pub fn add(&mut self, words: Vec<String>, means: T) {
        let same_start = self.0.entry(words[0].clone()).or_default();
        let place = same_start.partition_point(|(other, _)| other.len() >= words.len());
        same_start.insert(place, (words, means));
    }

    /// The longest phrase that these words begin with: how many words it has, and what it means.
    pub fn at_start_of(&self, words: &[String]) -> Option<(usize, &T)> {
        let same_start = self.0.get(words.first()?)?;
        let found = same_start.iter().find(|(phrase, _)| words.starts_with(phrase))?;
        Some((found.0.len(), &found.1))
    }
}

/// Other ways to write some words, and the words they stand for: "Sr" for "senior", "front end" for "frontend".
static SPELLINGS: LazyLock<Phrases<Vec<String>>> = LazyLock::new(|| {
    let mut spellings = Phrases::default();
    for line in lines(include_str!("words/spellings.txt")) {
        let (word, others) = line
            .split_once(" = ")
            .expect("a word, an equals sign and its other spellings");
        for other in entries(others) {
            spellings.add(plain_words(&words(other)), plain_words(&words(word)));
        }
    }
    spellings
});

fn plain_words(words: &[Word]) -> Vec<String> {
    words.iter().map(|word| word.plain.clone()).collect()
}

/// The words of a text with one spelling for each. When some words take the place of others, the first has all of the text.
pub fn spelled_alike(text: &str) -> Vec<Word<'_>> {
    let words = words(text);
    let plain = plain_words(&words);
    let mut alike = Vec::with_capacity(words.len());
    let mut at = 0;
    while at < words.len() {
        let first = &words[at];
        let Some((count, means)) = SPELLINGS.at_start_of(&plain[at..]) else {
            alike.push(first.clone());
            at += 1;
            continue;
        };
        let last = &words[at + count - 1];
        let written = &text[first.start..last.start + last.text.len()];
        alike.extend(means.iter().enumerate().map(|(place, plain)| Word {
            text: if place == 0 { written } else { "" },
            plain: plain.clone(),
            gap: if place == 0 { first.gap } else { "" },
            start: first.start,
        }));
        at += count;
    }
    alike
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_for_a_woman_is_also_looked_for_as_most_ads_have_it() {
        for (hers, his) in [
            ("Erzieherin", "Erzieher"),
            ("Projektleiterin im Hochbau", "Projektleiter im Hochbau"),
            ("Architektin", "Architekt"),
            ("Köchin", "Koch"),
            ("Rechtsanwältin", "Rechtsanwalt"),
            ("Bankkauffrau", "Bankkaufmann"),
            ("Infirmière", "Infirmier"),
            ("Conseillère clientèle", "Conseiller clientèle"),
            ("Chargée de clientèle", "Chargé de clientèle"),
            ("Vendeuse", "Vendeur"),
            ("Directrice d'école", "Directeur d'école"),
            ("Técnica de laboratorio (turno)", "Técnico de laboratorio (turno)"),
            ("Psicóloga", "Psicólogo"),
            ("Diseñadora", "Diseñador"),
            ("Auxiliar administrativa", "Auxiliar administrativo"),
            ("Enfermera", "Enfermero"),
            ("Commessa", "Commesso"),
        ] {
            assert_eq!(as_most_ads_say(hers).as_deref(), Some(his), "{hers}");
        }
        for same in [
            "Registered Nurse",
            "Trainee",
            "Data Engineer",
            "Erzieher",
            "Chef de projet",
            "Kitchen Porter",
            "Sales Representative",
            "Office Manager",
            "",
        ] {
            assert_eq!(as_most_ads_say(same), None, "{same}");
        }
    }

    fn plain_words(text: &str) -> Vec<String> {
        super::plain_words(&words(text))
    }

    #[test]
    fn names_with_signs_in_them_are_one_word() {
        assert_eq!(plain_words("C++, C# and R&D"), ["c++", "c#", "and", "r&d"]);
        assert_eq!(plain_words("Node.js on ASP.NET"), ["nodejs", "on", "asp", "dotnet"]);
        assert_eq!(plain_words("Food & drinks. Next"), ["food", "drinks", "next"]);
        assert_eq!(
            plain_words("Köln, Straße, chargé d'affaires"),
            ["koln", "strasse", "charge", "d", "affaires"]
        );
    }

    #[test]
    fn all_forms_of_a_title_have_one_root() {
        for forms in [
            ["nurse", "nurses"],
            ["entwickler", "entwicklerin"],
            ["vendeur", "vendeuse"],
            ["infirmier", "infirmiere"],
            ["technicien", "technicienne"],
            ["enfermero", "enfermera"],
            ["vendedor", "vendedora"],
            ["directeur", "directrice"],
            ["architekt", "architektin"],
            ["psychologe", "psychologin"],
            ["sekretar", "sekretarin"],
            ["avocat", "avocate"],
            ["medical", "medicale"],
            ["psicologo", "psicologa"],
            ["arquitecto", "arquitecta"],
            ["direttore", "direttrice"],
            ["impiegato", "impiegata"],
        ] {
            assert_eq!(root(forms[0]), root(forms[1]), "{forms:?}");
        }
        assert_ne!(root("process"), root("proces"));
    }

    #[test]
    fn a_craft_and_who_does_it_have_one_stem() {
        for forms in [
            ["invoicing", "invoices"],
            ["therapy", "therapist"],
            ["development", "engineer"],
            ["programming", "developer"],
            ["engineering", "engineer"],
            ["management", "manager"],
        ] {
            assert_eq!(stem(forms[0]), stem(forms[1]), "{forms:?}");
        }
        assert_ne!(stem("list"), stem("lie"));
        assert_ne!(stem("production"), stem("products"));
    }

    #[test]
    fn other_spellings_become_one() {
        let alike = |text| super::plain_words(&spelled_alike(text));
        assert_eq!(alike("Front-End Dev"), ["frontend", "developer"]);
        assert_eq!(alike("Sr Eng Mgr"), ["senior", "engineer", "manager"]);
    }
}
