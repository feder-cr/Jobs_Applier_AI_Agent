//! What `--help` shows, laid out as the version in Python had it: people and agents know it that way.

use crate::screen::width;
use clap::{Arg, ArgAction, Command};

/// Wider lines are hard to read.
const WIDEST: usize = 80;
/// An option that is wider has its words on the next line.
const COLUMN: usize = 30;

/// What a command takes: `jobs [OPTIONS] [TITLE]...`
pub fn usage(command: &Command) -> String {
    if command.has_subcommands() {
        return "[OPTIONS] [COMMAND] [ARGS]...".into();
    }
    let mut usage = format!("{} [OPTIONS]", command.get_name());
    for argument in command.get_positionals() {
        let name = value_name(argument);
        let many = if matches!(argument.get_action(), ArgAction::Append) {
            "..."
        } else {
            ""
        };
        if argument.is_required_set() {
            usage += &format!(" {name}{many}");
        } else {
            usage += &format!(" [{name}]{many}");
        }
    }
    usage
}

fn value_name(argument: &Arg) -> &str {
    let names = argument.get_value_names().unwrap_or_default();
    names.first().map_or("", |name| name.as_str())
}

/// `program` is what the person types to run AIHawk.
pub fn help(program: &str, command: &Command) -> String {
    let width = width().min(WIDEST).max(52) - 2;
    let mut lines = vec![format!("Usage: {program} {}", usage(command)), String::new()];
    let about = command
        .get_long_about()
        .or(command.get_about())
        .map(ToString::to_string);
    for paragraph in about.unwrap_or_default().split("\n\n") {
        lines.extend(
            wrapped(&sentence(paragraph), width - 2)
                .iter()
                .map(|line| format!("  {line}")),
        );
        lines.push(String::new());
    }
    let mut options: Vec<(String, String)> = command.get_opts().map(option).collect();
    options.push(("-h, --help".into(), "Show this message and exit.".into()));
    lines.push("Options:".into());
    lines.extend(columns(&options, width));
    let mut commands: Vec<(String, String)> = command.get_subcommands().map(in_one_sentence).collect();
    if !commands.is_empty() {
        commands.sort();
        lines.extend([String::new(), "Commands:".into()]);
        lines.extend(columns(&commands, width));
    }
    lines.join("\n")
}

/// clap takes the last point of some texts away.
fn sentence(text: &str) -> String {
    format!("{}.", text.trim_end().trim_end_matches('.'))
}

fn in_one_sentence(command: &Command) -> (String, String) {
    let about = command.get_about().map(ToString::to_string).unwrap_or_default();
    let first = about.split_once(". ").map_or(about.as_str(), |(first, _)| first);
    (command.get_name().into(), sentence(first))
}

/// The option as it is typed, and what it is for.
fn option(option: &Arg) -> (String, String) {
    let name = option.get_long().unwrap_or_default();
    let mut words = sentence(&option.get_help().map(ToString::to_string).unwrap_or_default());
    if !option.get_action().takes_values() {
        return (format!("--{name}"), words);
    }
    let value = value_name(option);
    let known = option.get_possible_values();
    if value.contains("<=") {
        let usually = option.get_default_values().first().and_then(|value| value.to_str());
        let usually = usually.map(|value| format!("default: {value}; ")).unwrap_or_default();
        words += &format!("  [{usually}{value}]");
        return (format!("--{name} INTEGER RANGE"), words);
    }
    if known.is_empty() {
        return (format!("--{name} {value}"), words);
    }
    let known: Vec<&str> = known.iter().map(|value| value.get_name()).collect();
    (format!("--{name} [{}]", known.join("|")), words)
}

fn columns(rows: &[(String, String)], width: usize) -> Vec<String> {
    let widest = rows.iter().map(|(first, _)| first.len()).max().unwrap_or_default();
    let column = widest.min(COLUMN) + 2;
    let mut lines = Vec::new();
    for (first, second) in rows {
        let mut second = wrapped(second, (width - column - 2).max(10)).into_iter();
        if first.len() > COLUMN {
            lines.push(format!("  {first}"));
        } else {
            lines.push(format!("  {first:<column$}{}", second.next().unwrap_or_default()));
        }
        lines.extend(second.map(|line| format!("{:>1$}{line}", "", column + 2)));
    }
    lines
}

/// Two blanks in the text stay, but at the end of a line.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_inclusive(' ') {
        match lines.last_mut() {
            Some(line) if line.chars().count() + word.trim_end().chars().count() <= width => *line += word,
            _ => lines.push(word.into()),
        }
    }
    lines.iter().map(|line| line.trim_end().to_owned()).collect()
}
