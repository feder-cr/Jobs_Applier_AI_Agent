//! What is written, held to how AIHawk talks, and to whom it names.
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("the repository is there")
}

/// Every text under these folders, by its path in the repository.
fn texts(folders: &[&str]) -> Vec<(String, String)> {
    let root = root();
    let mut left: Vec<PathBuf> = folders.iter().map(|folder| root.join(folder)).collect();
    let mut texts = Vec::new();
    while let Some(at) = left.pop() {
        if at.is_dir() {
            let is_built = |path: &Path| {
                ["target", "node_modules", ".vercel"]
                    .iter()
                    .any(|name| path.ends_with(name))
            };
            let inside = fs::read_dir(&at).expect("it opens").flatten().map(|entry| entry.path());
            left.extend(inside.filter(|path| !is_built(path)));
        } else if let Ok(text) = fs::read_to_string(&at) {
            let path = at.strip_prefix(&root).expect("it is in there");
            texts.push((path.to_string_lossy().into_owned(), text));
        }
    }
    texts
}

/// "file:line what it says" for each line with it.
fn found(texts: &[(String, String)], pattern: &str) -> Vec<String> {
    let pattern = Regex::new(pattern).expect("a pattern");
    let mut found = Vec::new();
    for (file, text) in texts {
        for (at, line) in text.lines().enumerate().filter(|(_, line)| pattern.is_match(line)) {
            let line: String = line.trim().chars().take(160).collect();
            found.push(format!("{file}:{} {line}", at + 1));
        }
    }
    found
}

const NONE: [&str; 0] = [];

/// Where the words are that people read. Nobody who visits reads the tests.
fn pages() -> Vec<(String, String)> {
    let mut pages = texts(&["apps/web/src", "apps/web/assets/opengraph.alt.txt", "crates/ui/src"]);
    assert!(
        pages
            .iter()
            .any(|(file, _)| file == "apps/web/src/pages/still/about.rs")
    );
    assert!(pages.len() > 40, "it reads only {} files", pages.len());
    for (_, text) in &mut pages {
        let words = text.find("\n#[cfg(test)]\nmod ").unwrap_or(text.len());
        text.truncate(words);
    }
    pages.retain(|(file, _)| !file.contains("/tests/"));
    pages
}

#[test]
fn no_dashes_that_join_sentences_no_shouting_no_emoji() {
    let pages = pages();
    assert_eq!(found(&pages, "[\u{2013}\u{2014}]|&[mn]dash;"), NONE);
    let shouts = found(&pages, r#"(?i)[a-z’.]!(["<]|\s+[A-Z<]|\s*$)"#).into_iter();
    assert_eq!(
        shouts.filter(|line| !line.contains("macro_rules!")).collect::<Vec<_>>(),
        NONE
    );
    assert_eq!(found(&pages, r"\p{Extended_Pictographic}"), NONE);
}

#[test]
fn no_promises_nobody_can_keep_and_no_counts_that_go_stale() {
    let pages = pages();
    assert_eq!(found(&pages, "(?i)guarant"), NONE);
    let counts = r"(?i)\b(thousands|millions|billions) of\b|\b\d[\d,.]*\+? ?(k|m|million|thousand)?\+? (jobs|postings|companies)\b";
    // The invented search on "How it works" finds as many as it shows.
    let stale = found(&pages, counts)
        .into_iter()
        .filter(|line| !line.contains("18 jobs") && !line.contains(" /// "));
    assert_eq!(stale.collect::<Vec<_>>(), NONE);
}

/// Two things that a browser keeps under one name would erase each other.
#[test]
fn what_a_browser_keeps_has_a_name_of_its_own() {
    let files = texts(&["apps/web/src", "crates/ui/src", "crates/rules/src"]);
    let name = Regex::new(r#"const \w+: &str = "(aihawk-[a-z-]+)";"#).expect("a pattern");
    let mut names: Vec<_> = files
        .iter()
        .flat_map(|(_, text)| name.captures_iter(text))
        .map(|found| found[1].to_owned())
        .collect();
    assert!(names.len() > 5, "it finds only {names:?}");
    names.sort();
    let twice: Vec<_> = names.windows(2).filter(|pair| pair[0] == pair[1]).collect();
    assert_eq!(twice, [[""; 2]; 0]);
}

#[test]
fn nothing_in_the_site_follows_what_the_computer_is_set_to() {
    let mut files = texts(&["apps/web", "crates/ui"]);
    assert!(files.iter().any(|(file, _)| file == "crates/ui/assets/aihawk.css"));
    // The picture beside the title stands in a bar of the browser, and that is as dark as the computer is.
    files.retain(|(file, _)| file != "crates/ui/assets/icon.svg");
    assert_eq!(found(&files, r"\(prefers-color-scheme"), NONE);
}

/// AIHawk is a product of its own. The service behind it is named where the law asks who runs the website, in the one
/// folder that talks to it, in its library and in the names of its two settings, and nowhere else.
#[test]
fn nothing_names_the_service_behind_aihawk() {
    const LEGAL: &str = "apps/web/src/pages/still/legal.rs";
    let mut files = texts(&["apps", "crates", "xtask", ".github/workflows/rust.yml"]);
    assert!(files.len() > 100, "it reads only {} files", files.len());
    files.retain(|(file, _)| {
        // Whose the code is, is said in its license.
        !file.starts_with("crates/server/src/service/")
            && file != "crates/LICENSE"
            && !file.ends_with("xtask/tests/guards.rs")
    });
    let allowed =
        Regex::new(r#"TSENTA_API_(KEY|URL)|"https://api\.tsenta\.com/api/v1/partner"|^tsenta\.workspace = true$"#);
    let allowed = allowed.expect("a pattern");
    let (legal, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|(file, _)| file == LEGAL);
    let others: Vec<_> = others
        .into_iter()
        .map(|(file, text)| {
            let left: Vec<_> = text.lines().map(|line| allowed.replace_all(line, "")).collect();
            (file.clone(), format!("{file}\n{}", left.join("\n")))
        })
        .collect();
    assert_eq!(found(&others, "(?i)tsenta"), NONE);
    // Once in the terms, and once in what is kept.
    assert_eq!(found(&legal, "(?i)tsenta").len(), 2);
}

/// They pay for it, so they stay as they are: this order, this size, these links.
#[test]
fn the_readme_shows_both_sponsors() {
    let readme = fs::read_to_string(root().join("README.md")).expect("there is one");
    let pictures = "https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets";
    let first = readme.find(&format!(
        "<a href=\"https://tsenta.com\"><img alt=\"Tsenta, the API behind AIHawk's jobs and applications (sponsored)\" \
         src=\"{pictures}/sponsor-tsenta.webp\" width=\"300\"></a>"
    ));
    let second = readme.find(&format!(
        "<a href=\"https://decodo.com/deals/residential-offer?utm_medium=affiliate&utm_source=Federico+Elia\
         &promoter_id=15854270&fpr=7859773\"><img alt=\"Decodo residential proxies, free trial (sponsored)\" \
         src=\"{pictures}/decodo-residential-proxies-trial.png\" width=\"300\"></a>"
    ));
    assert!(first.is_some() && second.is_some(), "a sponsor is not as it was");
    assert!(first < second);
    for picture in ["sponsor-tsenta.webp", "decodo-residential-proxies-trial.png"] {
        assert!(root().join("assets").join(picture).is_file(), "{picture} is gone");
    }
}
