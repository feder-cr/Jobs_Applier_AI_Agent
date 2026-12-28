//! What each command does.

mod account;
mod apply;
mod buy;
mod connect;
mod inbox;
mod jobs;
mod link;
mod review;

use crate::args::Command;
use crate::ending::{End, Exit, Failure};
use crate::home::{Home, command, key_is_in_the_environment};
use crate::screen::{is_attended, note, out};
use crate::session::{Session, door};
use crate::{browser, wording};
use std::future::Future;
use std::path::Path;
use tokio::signal::ctrl_c;

pub async fn run(command: Command) -> Result<(), End> {
    match command {
        // It hears Ctrl+C itself, and gives back the work it has in hand.
        Command::Link { sign_out: true, .. } => link::forget(&Session::open(home()?)?.home).await,
        Command::Link { plan, .. } => link::run(&Session::open(home()?)?.home, plan).await,
        Command::Web => show_link(door(None)?.site()),
        Command::Connect { agent } => until_ctrl_c(connect::run(agent.as_deref())).await,
        Command::Login { email, code } => {
            let mut session = Session::open(home()?)?;
            until_ctrl_c(account::login(&mut session, email, code)).await
        }
        command => {
            let mut session = Session::open(home()?)?;
            is_signed_in(&session)?;
            until_ctrl_c(with_account(&mut session, command)).await
        }
    }
}

async fn with_account(session: &mut Session, command: Command) -> Result<(), End> {
    match command {
        Command::Account(print) => account::show(session, print.json).await,
        Command::Answer(given) => review::answer(session, given).await,
        Command::Applications(given) => apply::list(session, given).await,
        Command::Apply(given) => apply::run(session, given).await,
        Command::Buy(given) => buy::run(session, given).await,
        Command::Inbox(given) => inbox::run(session, given).await,
        Command::Job { id, print } => jobs::one(session, &id, print.json).await,
        Command::Jobs(given) => jobs::list(session, given).await,
        Command::Logout => account::logout(session).await,
        Command::Mail(print) => inbox::address(session, print.json).await,
        Command::Profile { set, print } => account::profile(session, &set, print.json).await,
        Command::Resume { file, print } => account::resume(session, file.as_deref(), print.json).await,
        Command::Review(given) => review::run(session, given).await,
        // These need no account.
        Command::Connect { .. } | Command::Link { .. } | Command::Login { .. } | Command::Web => Ok(()),
    }
}

/// `aihawk` alone, or with a resume: what it can do, and the website, which has the same account.
pub fn alone(resume: Option<&Path>) -> Result<(), End> {
    let resume = resume.map(|file| file.to_string_lossy().into_owned());
    if let Some(file) = resume {
        let file = shlex::try_quote(&file).unwrap_or(file.as_str().into());
        note(&format!(
            "To send this resume to your account, run: aihawk resume {file}\n"
        ));
    }
    note(WHAT_IT_DOES);
    note(&format!(
        "All of them: {} --help\n\nThe website has the same account:",
        command()
    ));
    show_link(door(None)?.site())
}

const WHAT_IT_DOES: &str = "Find the jobs that fit you, and apply from your terminal:

  aihawk login        sign in, or make an account
  aihawk resume FILE  send your resume
  aihawk jobs         the jobs for what you look for
  aihawk apply ID     fill in a company's form, which waits for you to read it
  aihawk review ID    read it, and send it or not
  aihawk link         use your ChatGPT plan or your Claude plan on the website
";

fn home() -> Result<Home, End> {
    Home::of_the_person().map_err(|error| End::NotStarted(error.to_string()))
}

/// Ctrl+C stops the work, and nothing that was done is undone. A question on the screen hears it first, and says so on its
/// own line.
async fn until_ctrl_c<T>(work: impl Future<Output = Result<T, End>>) -> Result<T, End> {
    tokio::select! {
        biased;
        done = work => done,
        _ = ctrl_c() => Err(End::Aborted { at_a_question: false }),
    }
}

fn is_signed_in(session: &Session) -> Result<(), End> {
    if session.home.account_key().is_none() {
        let words = "You are not signed in. Run: aihawk login";
        return Err(Failure::new(words)
            .named("signed_out")
            .with_exit(Exit::SignedOut)
            .into());
    }
    if has_to_be_told(session)? {
        // A key put in the environment by someone who knew AIHawk as a program that sent nothing to anyone.
        note(&format!("{}\n", wording::CHANGED));
        session.store.set_state(wording::TOLD, "yes")?;
    }
    Ok(())
}

/// Whether the person knows the version that opened a browser, and has not read yet that this one works differently.
fn has_to_be_told(session: &Session) -> Result<bool, End> {
    Ok(session.home.was_here_before() && session.store.state(wording::TOLD)?.is_none())
}

fn refuse_the_key_of_the_environment(words: &str) -> Result<(), End> {
    if key_is_in_the_environment() {
        return Err(Failure::new(words).into());
    }
    Ok(())
}

/// The address on stdout, whole, and the person's browser on it when there is someone to see it.
fn show_link(url: &str) -> Result<(), End> {
    out(url)?;
    if is_attended() {
        browser::open(url);
    }
    Ok(())
}

/// `NAME=VALUE` options, in the order given.
fn pairs(given: &[String]) -> Result<Vec<(&str, &str)>, End> {
    given.iter().map(|text| pair(text)).collect()
}

fn pair(text: &str) -> Result<(&str, &str), End> {
    let (name, value) = text.split_once('=').unwrap_or(("", text));
    if name.trim().is_empty() {
        let name = if text.contains('=') { name } else { text };
        return Err(End::WrongUse(format!("Write it as NAME=VALUE, not '{name}'.")));
    }
    Ok((name.trim(), value))
}
