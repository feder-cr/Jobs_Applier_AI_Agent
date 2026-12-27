//! The tools as an app has always known them, and what they do when it calls them.

use serde_json::Value;

/// The list as it was before this version, to the letter: an app may keep it, and gives it to its model.
#[test]
fn the_tools_are_the_ones_the_apps_know() {
    let known: Value = serde_json::from_str(include_str!("tests/tools.json")).unwrap();
    let (ours, known) = (super::tools::list().to_string(), known.to_string());
    let same = ours
        .bytes()
        .zip(known.bytes())
        .take_while(|(ours, known)| ours == known)
        .count();
    let from_there = |list: &str| {
        String::from_utf8_lossy(&list.as_bytes()[same.saturating_sub(400)..])
            .chars()
            .take(600)
            .collect::<String>()
    };
    assert!(
        ours == known,
        "ours: {}\nknown: {}",
        from_there(&ours),
        from_there(&known)
    );
}
