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

/// Whether an entry among the jobs is none. People write what it was where the title stands, or where the company does.
pub fn is_no_work(work: &Work) -> bool {
    let is_leave = starts_with_leave(&work.position) || LISTS.always.contains(&plain_words(&work.name));
    let says_work = |text: &str| Title::read(text).sure == Sure::Named || says_what_someone_is(text);
    is_leave && !says_work(&work.position) && !says_work(&work.name) || is_for_own_family(work)
}

/// "Elternzeit (drei Kinder)", "Career break to care for my mother". Who covers the leave of others works.
fn starts_with_leave(text: &str) -> bool {
    const MOST_WORDS: usize = 5;
    const COVER: [&str; 3] = ["cover", "replacement", "vertretung"];
    let words = plain_words(text);
    let is_leave = (1..=words.len().min(MOST_WORDS)).any(|count| LISTS.always.contains(&words[..count]));
    is_leave && !words.iter().any(|word| COVER.contains(&word.as_str()))
}

/// The words are the ones for paid work as well, so the company has to say more: there is none, or it is their own family.
fn is_for_own_family(work: &Work) -> bool {
    let company = plain_words(&work.name);
    let is_own = company
        .iter()
        .all(|word| is_small(word) || LISTS.own_family.contains(word));
    is_own && LISTS.at_home.contains(&plain_words(&work.position))
}
