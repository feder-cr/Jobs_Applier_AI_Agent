//! The pages that say what can be typed are true: docs/cli.md, docs/configuration.md and the README.

use super::*;
use std::collections::BTreeSet;

const COMMANDS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/cli.md"));
const SETTINGS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/configuration.md"));
const README: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md"));

/// The words of a line as a shell splits it: quotes keep words together, and a # begins a comment.
fn split(line: &str) -> Vec<String> {
    let (mut words, mut word, mut is_quoted) = (Vec::new(), String::new(), false);
    for letter in line.chars() {
        match letter {
            '"' => is_quoted = !is_quoted,
            '#' if !is_quoted && word.is_empty() => break,
            ' ' if !is_quoted => words.extend(Some(std::mem::take(&mut word)).filter(|word| !word.is_empty())),
            letter => word.push(letter),
        }
    }
    words.extend(Some(word).filter(|word| !word.is_empty() && word != "..."));
    words
}

fn is_a_command(typed: &str) -> Result<(), String> {
    match read("aihawk", &split(typed)) {
        Asked::Command { .. } => Ok(()),
        Asked::Wrong(words) => Err(words),
        Asked::Alone(_) | Asked::ToSee(_) => Err("no command".into()),
    }
}

/// What a page writes `like this`.
fn typed_in(page: &str) -> impl Iterator<Item = &str> {
    page.lines()
        .filter(|line| !line.starts_with("```"))
        .flat_map(|line| line.split('`').skip(1).step_by(2))
}

#[test]
fn every_command_of_the_pages_can_be_typed_that_way() {
    let examples = [README, COMMANDS]
        .into_iter()
        .flat_map(str::lines)
        .filter_map(|line| line.strip_prefix("aihawk "));
    let named = typed_in(COMMANDS)
        .filter_map(|typed| typed.strip_prefix("aihawk "))
        // The first opens the app with a resume, and the second only names the command.
        .filter(|typed| !["Jane-Doe.pdf", "apply"].contains(typed));
    let all: Vec<_> = examples.chain(named).collect();
    assert!(all.len() > 50, "{all:?}");
    for typed in all {
        assert_eq!(is_a_command(typed), Ok(()), "aihawk {typed}");
    }
}

#[test]
fn every_command_and_option_is_in_the_page_and_no_other() {
    let written: Vec<_> = typed_in(COMMANDS)
        .filter_map(|typed| typed.strip_prefix("aihawk "))
        .collect();
    let known = Typed::command();
    for command in known.get_subcommands() {
        let name = command.get_name();
        assert!(
            written.iter().any(|typed| typed.split(' ').next() == Some(name)),
            "{name}"
        );
    }
    let options: BTreeSet<_> = known
        .get_subcommands()
        .flat_map(clap::Command::get_arguments)
        .filter_map(clap::Arg::get_long)
        .collect();
    let documented: BTreeSet<_> = typed_in(COMMANDS)
        .filter(|typed| typed.starts_with("aihawk ") || typed.starts_with("--"))
        .flat_map(|typed| typed.split(' '))
        .filter_map(|word| word.strip_prefix("--"))
        .collect();
    assert_eq!(documented, options);
}

#[test]
fn every_variable_of_the_environment_is_in_the_page_and_no_other() {
    fn named_in(folder: &Path, names: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                named_in(&path, names);
                continue;
            }
            let code = std::fs::read_to_string(path).unwrap();
            names.extend(code.split("\"AIHAWK_").skip(1).filter_map(|rest| {
                let (name, _) = rest.split_once('"')?;
                let is_a_name =
                    !name.is_empty() && name.chars().all(|letter| letter == '_' || letter.is_ascii_uppercase());
                is_a_name.then(|| format!("AIHAWK_{name}"))
            }));
        }
    }
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut used = BTreeSet::from(["NO_COLOR".to_owned()]);
    named_in(&here.join("src"), &mut used);
    named_in(&here.join("../../crates/client/src"), &mut used);
    let (_, table) = SETTINGS.split_once("## Environment variables\n").unwrap();
    let (table, _) = table.split_once("\n## ").unwrap();
    let documented: BTreeSet<_> = table
        .lines()
        .filter_map(|line| Some(line.strip_prefix("| `")?.split_once('`')?.0.to_owned()))
        .collect();
    assert_eq!(documented, used);
}
