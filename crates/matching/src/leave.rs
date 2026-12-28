//! Leave, a career break, a sabbatical and care for one's own family: entries among the jobs of a resume that are no work.

use crate::title::{Sure, Title, says_what_someone_is};
use crate::words::{entries, lines, plain, words};
use crate::work::is_small;
use contract::Work;
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Default)]
struct Lists {
    always: HashSet<Vec<String>>,
    at_home: HashSet<Vec<String>>,
    own_family: HashSet<String>,
}

static LISTS: LazyLock<Lists> = LazyLock::new(|| {
    let mut lists = Lists::default();
    let mut section = "";
    for line in lines(include_str!("words/leave.txt")) {
        if let Some(heading) = line.strip_prefix("== ") {
            section = heading;
            continue;
        }
        for entry in entries(line) {
            match section {
                "always" => drop(lists.always.insert(plain_words(entry))),
                "at home" => drop(lists.at_home.insert(plain_words(entry))),
                "own family" => drop(lists.own_family.insert(plain(entry))),
                _ => panic!("{section:?} is no section of this list"),
            }
        }
    }
    lists
});

fn plain_words(text: &str) -> Vec<String> {
    words(text).into_iter().map(|word| word.plain).collect()
}

/// The jobs of a resume, without the entries that are none.
pub fn without_leave(all: &[Work]) -> Vec<Work> {
    let worked: Vec<Work> = all.iter().filter(|work| !is_leave(work)).cloned().collect();
    let for_others: Vec<Work> = worked.iter().filter(|work| !is_for_own_family(work)).cloned().collect();
    // Who has done nothing else may well have been paid for it.
    if for_others.is_empty() { worked } else { for_others }
}

/// People write what it was where the title stands, or where the company does.
pub fn is_leave(work: &Work) -> bool {
    let is_leave = starts_with_leave(&work.position) || LISTS.always.contains(&plain_words(&work.name));
    let names_work = |text: &str| Title::read(text).sure == Sure::Named;
    is_leave && !names_work(&work.position) && !says_what_someone_is(&work.position) && !names_work(&work.name)
}

/// "Elternzeit (drei Kinder)", "On sabbatical", "Career break to care for my mother". Who stands in for someone on leave works.
fn starts_with_leave(text: &str) -> bool {
    const MOST_WORDS: usize = 5;
    const WORKS: [&str; 11] = [
        "cover",
        "replacement",
        "substitute",
        "relief",
        "volunteer",
        "vertretung",
        "remplacement",
        "sustitucion",
        "substituicao",
        "sostituzione",
        "vervanging",
    ];
    let words = plain_words(text);
    let is_before_it = |word: &String| is_small(word) || word == "on" || word == "currently";
    let from = words.iter().position(|word| !is_before_it(word)).unwrap_or(0);
    let words = &words[from..];
    let is_leave = (1..=words.len().min(MOST_WORDS)).any(|count| LISTS.always.contains(&words[..count]));
    is_leave && !words.iter().any(|word| WORKS.contains(&word.as_str()))
}

/// The words are the ones for paid work as well, so the company has to say more: there is none, or it is their own family.
fn is_for_own_family(work: &Work) -> bool {
    let company = plain_words(&work.name);
    let is_own = company
        .iter()
        .all(|word| is_small(word) || LISTS.own_family.contains(word));
    is_own && LISTS.at_home.contains(&plain_words(&work.position))
}
