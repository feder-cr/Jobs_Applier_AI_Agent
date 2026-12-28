//! Studies by their names, with what someone starts as after them.

use crate::words::{Phrases, entries, lines, root, words};
use std::sync::LazyLock;

static STUDIES: LazyLock<Phrases<&str>> = LazyLock::new(|| {
    let mut studies = Phrases::default();
    for line in lines(include_str!("words/studies.txt")) {
        let (names, title) = line.split_once(" = ").expect("studies, an equals sign and a title");
        entries(names).for_each(|name| studies.add(roots(name), title));
    }
    studies
});

fn roots(text: &str) -> Vec<String> {
    words(text).iter().map(|word| root(&word.plain)).collect()
}

/// What someone starts as after the first studies that a text names: "Financial Analyst" for "B.A. in Economics".
pub fn work_after(text: &str) -> Option<&'static str> {
    let roots = roots(text);
    let named = (0..roots.len()).find_map(|at| STUDIES.at_start_of(&roots[at..]));
    named.map(|(_, title)| *title)
}
