//! aihawk: AIHawk in the terminal.

mod args;
mod browser;
mod commands;
mod countries;
mod ending;
mod forms;
mod help;
mod home;
mod json;
mod locks;
mod plans;
mod posting;
mod profile;
mod resume;
mod screen;
mod session;
mod show;
mod store;
mod wording;

// The site that the tests of the whole program see.
#[cfg(test)]
#[allow(dead_code)]
#[path = "../tests/cli/site.rs"]
mod site;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../crates/client/tests/wire/mod.rs"]
mod wire;

use args::Asked;
use std::env::args_os;
use std::process::ExitCode;

fn main() -> ExitCode {
    let program = home::command();
    let typed: Vec<String> = args_os()
        .skip(1)
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let (ended, name, as_json) = match args::read(&program, &typed) {
        Asked::ToSee(text) => (screen::out(&text), None, false),
        Asked::Wrong(words) => {
            screen::say(&words);
            return ExitCode::from(ending::Exit::WrongUse as u8);
        }
        Asked::Alone(resume) => (commands::alone(resume.as_deref()), None, false),
        Asked::Command { command, name, as_json } => (run(command), Some(name), as_json),
    };
    let Err(end) = ended else {
        return ExitCode::SUCCESS;
    };
    let (words, exit) = end.told(as_json, |words| args::wrong_use(&program, name.as_deref(), words));
    if !words.is_empty() {
        screen::say(&words);
    }
    ExitCode::from(exit)
}

fn run(command: args::Command) -> Result<(), ending::End> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    let runtime = runtime.map_err(|error| ending::End::NotStarted(error.to_string()))?;
    let ended = runtime.block_on(commands::run(command));
    // A line that is waited for on the keyboard does not hold up the end.
    runtime.shutdown_background();
    ended
}
