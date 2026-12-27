//! What can be typed after `aihawk`: docs/cli.md says what each command prints. What is wrong with it is said in the words
//! the version in Python had, because people and agents have learned them.

use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand};
use contract::{AiPlan, ApplicationStatus, PackSize};
use std::path::{Path, PathBuf};

/// Find the jobs that fit you, and apply from your terminal.
#[derive(Parser)]
#[command(
    name = "aihawk",
    version,
    args_override_self = true,
    disable_help_subcommand = true,
    disable_help_flag = true,
    disable_version_flag = true
)]
struct Typed {
    /// Show the version and exit.
    #[arg(long, action = ArgAction::Version)]
    version: (),
    /// Show this message and exit.
    #[arg(short = 'h', long, global = true, action = ArgAction::Help)]
    help: (),
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// See what a company still asks, and answer it. The application goes on once every question has its answer.
    Answer(Answer),
    /// Who is signed in, and how many applications are left.
    Account(Json),
    /// Your applications, the newest first, or one of them with its questions and answers.
    Applications(Applications),
    /// Apply to jobs, by their ids or the addresses of their postings. Each company's form is filled in and waits for you
    /// to read it.
    Apply(Apply),
    /// Buy a pack of applications: prints the address of the payment page. Without a number, what the packs cost.
    Buy(Buy),
    /// Let your coding agent look for jobs and prepare applications. It signs in by itself, in your browser.
    Connect {
        #[arg(value_name = "claude|codex|cursor", value_parser = ["claude", "codex", "cursor"], hide_possible_values = true)]
        agent: Option<String>,
    },
    /// The mail that came to your AIHawk address, or one message.
    Inbox(Inbox),
    /// One job, as its posting says it.
    Job {
        #[arg(value_name = "ID")]
        id: String,
        #[command(flatten)]
        print: Json,
    },
    /// Look for jobs. With nothing given, the search of your profile.
    Jobs(Jobs),
    /// Use your ChatGPT plan or your Claude plan on AIHawk's website (new).
    ///
    /// The website's scores, resumes and suggested answers are then made on this computer, for as long as this runs. PLAN is
    /// chatgpt or claude; without it, the one used here before, or else chatgpt. Claude is the Claude Code you installed and
    /// signed in to.
    Link {
        #[arg(value_name = "chatgpt|claude", value_parser = plan(), hide_possible_values = true)]
        plan: Option<AiPlan>,
        /// Sign out of ChatGPT on this computer, and forget its link to the website.
        #[arg(long)]
        sign_out: bool,
    },
    /// Sign in, or make an account, with a code sent to your email.
    Login {
        /// Where the code is sent.
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        email: Option<String>,
        /// The code that came, for a sign-in started with --email.
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        code: Option<String>,
    },
    /// Sign this computer out.
    Logout,
    /// The address companies write to you at. Read what came with aihawk inbox.
    Mail(Json),
    /// Your details and what you look for.
    Profile {
        /// Change a line, by the name shown. Several titles have a comma between them, several places a semicolon.
        #[arg(long = "set", value_name = "NAME=VALUE", allow_hyphen_values = true)]
        set: Vec<String>,
        #[command(flatten)]
        print: Json,
    },
    /// Send your resume, a PDF of up to 4 MB, or see which one your account has.
    Resume {
        #[arg(value_name = "FILE")]
        file: Option<String>,
        #[command(flatten)]
        print: Json,
    },
    /// Read a company's form as it is filled in, change it, and send it or not.
    Review(Review),
    /// Open AIHawk's website, which has the same account.
    Web,
}

#[derive(Debug, Clone, Copy, clap::Args)]
pub struct Json {
    /// Print JSON, for a program to read.
    #[arg(long)]
    pub json: bool,
}

/// Which part of a long list.
#[derive(Debug, clap::Args)]
pub struct Part {
    /// How many at most.
    #[arg(long, value_name = "1<=x<=100", default_value_t = 50, value_parser = clap::value_parser!(i64).range(1..=100), allow_hyphen_values = true)]
    pub limit: i64,
    /// Go on from here: the nextCursor of the last answer.
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
    pub cursor: Option<String>,
}

#[derive(Debug, clap::Args)]
pub struct Jobs {
    #[arg(value_name = "TITLE")]
    pub titles: Vec<String>,
    /// A city, region or country. Can be given more than once.
    #[arg(long = "where", value_name = "PLACE", allow_hyphen_values = true)]
    pub places: Vec<String>,
    /// Remote jobs too.
    #[arg(long)]
    pub remote: bool,
    /// Posted within this many days.
    #[arg(long, value_name = "1<=x<=30", value_parser = clap::value_parser!(i64).range(1..=30), allow_hyphen_values = true)]
    pub days: Option<i64>,
    /// Leave out titles with this word. Can be given more than once.
    #[arg(long, value_name = "WORD", allow_hyphen_values = true)]
    pub exclude: Vec<String>,
    #[command(flatten)]
    pub part: Part,
    #[command(flatten)]
    pub print: Json,
}

#[derive(Debug, clap::Args)]
pub struct Apply {
    #[arg(value_name = "ID", required = true)]
    pub ids: Vec<String>,
    /// Send each form as soon as it is filled in, without showing it to you.
    #[arg(long)]
    pub no_review: bool,
    /// With --no-review: yes to this list of jobs, without being asked.
    #[arg(long)]
    pub yes: bool,
    #[command(flatten)]
    pub print: Json,
}

#[derive(Debug, clap::Args)]
pub struct Applications {
    #[arg(value_name = "ID")]
    pub id: Option<String>,
    /// Only these.
    #[arg(long, value_name = "STATUS", value_parser = status(), allow_hyphen_values = true)]
    pub status: Option<ApplicationStatus>,
    #[command(flatten)]
    pub part: Part,
    #[command(flatten)]
    pub print: Json,
}

#[derive(Debug, clap::Args)]
pub struct Review {
    #[arg(value_name = "ID")]
    pub id: String,
    /// Change a field, by its id or its label. Given twice for one field, both values. An empty value leaves it out.
    #[arg(long = "set", value_name = "FIELD=VALUE", allow_hyphen_values = true)]
    pub set: Vec<String>,
    /// Send the application, once you have read it.
    #[arg(long)]
    pub send: bool,
    /// Do not apply. Nothing is sent, and it uses none of your applications.
    #[arg(long)]
    pub reject: bool,
    /// With --send or --reject: the form that was read, by the id printed with it.
    #[arg(long, value_name = "REVIEW_ID", allow_hyphen_values = true)]
    pub form: Option<String>,
    #[command(flatten)]
    pub print: Json,
}

#[derive(Debug, clap::Args)]
pub struct Answer {
    #[arg(value_name = "ID")]
    pub id: String,
    /// An answer, by the question's id or its words. Given twice for one question, both values.
    #[arg(long = "set", value_name = "QUESTION=VALUE", allow_hyphen_values = true)]
    pub set: Vec<String>,
    #[command(flatten)]
    pub print: Json,
}

#[derive(Debug, clap::Args)]
pub struct Inbox {
    #[arg(value_name = "ID")]
    pub id: Option<String>,
    #[command(flatten)]
    pub part: Part,
    #[command(flatten)]
    pub print: Json,
}

#[derive(Debug, clap::Args)]
pub struct Buy {
    #[arg(value_name = "100|250|1000", value_parser = pack(), hide_possible_values = true)]
    pub applications: Option<PackSize>,
    /// Wait until it is paid.
    #[arg(long)]
    pub wait: bool,
    #[command(flatten)]
    pub print: Json,
}

/// One of a few names, as the thing it names.
fn one_of<T: Clone + Send + Sync + 'static>(
    names: impl IntoIterator<Item = &'static str>,
    named: fn(&str) -> Option<T>,
) -> impl TypedValueParser<Value = T> {
    PossibleValuesParser::new(names).try_map(move |name| named(&name).ok_or("no such name"))
}

fn plan() -> impl TypedValueParser<Value = AiPlan> {
    one_of(AiPlan::ALL.iter().map(|plan| plan.as_str()), AiPlan::named)
}

fn status() -> impl TypedValueParser<Value = ApplicationStatus> {
    one_of(
        ApplicationStatus::ALL.iter().map(|status| status.as_str()),
        ApplicationStatus::named,
    )
}

fn pack() -> impl TypedValueParser<Value = PackSize> {
    one_of(["100", "250", "1000"], |size| {
        PackSize::try_from(size.parse::<i64>().ok()?).ok()
    })
}

/// What a command takes, as its help and its errors show it.
fn usage(command: Option<&str>) -> &'static str {
    match command {
        Some("answer") => "answer [OPTIONS] ID",
        Some("account") => "account [OPTIONS]",
        Some("applications") => "applications [OPTIONS] [ID]",
        Some("apply") => "apply [OPTIONS] ID...",
        Some("buy") => "buy [OPTIONS] [100|250|1000]",
        Some("connect") => "connect [OPTIONS] [claude|codex|cursor]",
        Some("inbox") => "inbox [OPTIONS] [ID]",
        Some("job") => "job [OPTIONS] ID",
        Some("jobs") => "jobs [OPTIONS] [TITLE]...",
        Some("link") => "link [OPTIONS] [chatgpt|claude]",
        Some("login") => "login [OPTIONS]",
        Some("logout") => "logout [OPTIONS]",
        Some("mail") => "mail [OPTIONS]",
        Some("profile") => "profile [OPTIONS]",
        Some("resume") => "resume [OPTIONS] [FILE]",
        Some("review") => "review [OPTIONS] ID",
        Some("web") => "web [OPTIONS]",
        _ => "[OPTIONS] [COMMAND] [ARGS]...",
    }
}

/// What was asked for.
pub enum Asked {
    /// `aihawk` alone, or with a resume.
    Alone(Option<PathBuf>),
    Command {
        command: Command,
        /// How it is called, for what is wrong with its options.
        name: String,
        /// Whether what goes wrong is told as JSON too.
        as_json: bool,
    },
    /// The help or the version.
    ToSee(String),
    /// What is wrong with what was typed.
    Wrong(String),
}

/// `program` is what the person types to run AIHawk.
pub fn read(program: &str, typed: &[String]) -> Asked {
    let known = Typed::command();
    let first = typed.first().map(String::as_str);
    let named = first.filter(|first| known.find_subcommand(first).is_some());
    if let Some(first) = first.filter(|first| named.is_none() && !first.starts_with('-')) {
        // What is not the name of a command is a resume.
        let file = Path::new(first);
        return if file.is_file() {
            Asked::Alone(Some(file.into()))
        } else {
            let words = format!("There is no command and no file called '{first}'.");
            Asked::Wrong(wrong_use(program, None, &words))
        };
    }
    let known = known
        .override_usage(format!("{program} {}", usage(None)))
        .mut_subcommands(|command| {
            let usage = format!("{program} {}", usage(Some(command.get_name())));
            command.override_usage(usage)
        });
    let read = known.try_get_matches_from([program].into_iter().chain(typed.iter().map(String::as_str)));
    let found = read.and_then(|found| Ok((Typed::from_arg_matches(&found)?.command, found)));
    match found {
        Ok((None, _)) => Asked::Alone(None),
        Ok((Some(command), found)) => {
            let (name, options) = found.subcommand().unwrap_or(("", &found));
            Asked::Command {
                command,
                name: name.into(),
                as_json: matches!(options.try_get_one("json"), Ok(Some(true))),
            }
        }
        Err(error) if error.kind() == ErrorKind::DisplayVersion => {
            Asked::ToSee(format!("{program}, version {}", env!("CARGO_PKG_VERSION")))
        }
        Err(error) if !error.use_stderr() => Asked::ToSee(error.to_string().trim_end().into()),
        Err(error) => Asked::Wrong(words_of(&error, program, named)),
    }
}

/// How the command is written, and what was wrong.
pub fn wrong_use(program: &str, command: Option<&str>, words: &str) -> String {
    let asked = command.map_or_else(|| program.to_owned(), |command| format!("{program} {command}"));
    format!(
        "Usage: {program} {}\nTry '{asked} --help' for help.\n\nError: {words}",
        usage(command)
    )
}

/// What clap found wrong.
fn words_of(error: &clap::Error, program: &str, command: Option<&str>) -> String {
    let given = |kind| match error.get(kind) {
        Some(ContextValue::String(text)) => vec![text.clone()],
        Some(ContextValue::Strings(texts)) => texts.clone(),
        _ => Vec::new(),
    };
    let one = |kind| given(kind).into_iter().next().unwrap_or_default();
    let argument = one(ContextKind::InvalidArg);
    let value = one(ContextKind::InvalidValue);
    // "--limit <1<=x<=100>" is the option of that name, and "<ID>..." the argument.
    let name = match argument.split_once(' ') {
        Some((option, _)) if option.starts_with('-') => option.to_owned(),
        _ => argument.replace(['<', '>'], ""),
    };
    let words = match error.kind() {
        ErrorKind::UnknownArgument if argument.starts_with('-') => match one(ContextKind::SuggestedArg) {
            alike if alike.is_empty() => format!("No such option '{argument}'."),
            alike => format!("No such option '{argument}'. Did you mean '{alike}'?"),
        },
        ErrorKind::UnknownArgument => format!("Got unexpected extra argument ({argument})"),
        ErrorKind::MissingRequiredArgument => format!("Missing argument '{name}'."),
        ErrorKind::InvalidValue if value.is_empty() => {
            return format!("Error: Option '{name}' requires an argument.");
        }
        ErrorKind::TooManyValues => return format!("Error: Option '{name}' does not take a value."),
        ErrorKind::InvalidValue => {
            let known: Vec<String> = given(ContextKind::ValidValue)
                .iter()
                .map(|known| format!("'{known}'"))
                .collect();
            format!(
                "Invalid value for '{name}': '{value}' is not one of {}.",
                known.join(", ")
            )
        }
        ErrorKind::ValueValidation => {
            let most = if name == "--days" { 30 } else { 100 };
            match value.parse::<i64>() {
                Ok(_) => format!("Invalid value for '{name}': {value} is not in the range 1<=x<={most}."),
                Err(_) => format!("Invalid value for '{name}': '{value}' is not a valid integer range."),
            }
        }
        _ => error.to_string().trim_start_matches("error: ").trim_end().into(),
    };
    wrong_use(program, command, &words)
}
