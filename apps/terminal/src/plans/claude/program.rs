//! Claude Code itself: where it is, how old it is, whether it is signed in, and how it is run for a task.

use super::running::Running;
use crate::json::one_line;
use contract::AiTaskKind;
use rules::ai_tasks::{instructions_for, schema_for};
use serde::Deserialize;
use std::io::{IsTerminal, stdin};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::time::timeout;

const MISSING: &str = "Claude Code is not installed on this computer. Install it from https://code.claude.com/docs/en/setup, \
     sign in to it with your Claude account, then try again.";
const NATIVE: &str = "On Windows, AIHawk needs Claude Code from its own installer, not from npm. Install it from \
     https://code.claude.com/docs/en/setup, then try again.";

/// With these, Claude Code would bill a key, a company's cloud account or another address in place of the person's plan, so
/// they are not passed on.
const NOT_PASSED: [&str; 10] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_CUSTOM_HEADERS",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_USE_MANTLE",
    "CLAUDE_CODE_USE_ANTHROPIC_AWS",
    "CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD",
];
/// How Claude Code says it is signed in with a Claude plan: in the app, or with a token of `claude setup-token`. Others bill
/// a key or a cloud account.
const PLAN_SIGN_INS: [&str; 2] = ["claude.ai", "oauth_token"];
/// The oldest Claude Code that knows every option of `LOCKED`: --permission-prompts came in 2.1.259.
const OLDEST: [u64; 3] = [2, 1, 259];
/// How long its sign-in may be looked at.
const PATIENCE: Duration = Duration::from_secs(30);

/// How Claude Code is run for a task: everything it could take from this computer is off, and the one tool it has is the
/// answer's shape.
#[rustfmt::skip]
const LOCKED: [&str; 18] = [
    "-p",
    "--output-format", "stream-json",
    "--verbose",
    "--tools", "",
    "--strict-mcp-config",
    // Without it Claude Code reads any file a message names with @, such as @~/.ssh/id_rsa in a job's text, even with no
    // tools.
    "--restricted",
    "--safe-mode",
    "--disable-slash-commands",
    "--no-chrome",
    "--no-session-persistence",
    "--permission-prompts", "none",
    "--setting-sources", "",
    "--max-turns", "3",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ready,
    SignedOut,
    Missing,
    /// It does not know every option it is run with.
    Old,
}

/// The person's Claude Code. On Windows, the program of one from npm, if there is one.
pub fn find() -> Option<PathBuf> {
    // A task runs in another folder, where a place told from this one would be nowhere.
    let found = std::path::absolute(which::which("claude").ok()?).ok()?;
    if is_a_script(&found) {
        // Windows runs a .cmd through cmd.exe, which cuts the instructions at their first line break.
        return beside_the_script(&found).into_iter().find(|program| program.is_file());
    }
    Some(found)
}

/// What to tell a person whose Claude Code was not found.
pub fn why_missing() -> &'static str {
    match which::which("claude") {
        Ok(found) if is_a_script(&found) => NATIVE,
        _ => MISSING,
    }
}

fn is_a_script(program: &Path) -> bool {
    let ending = program.extension().unwrap_or_default();
    cfg!(windows) && (ending.eq_ignore_ascii_case("cmd") || ending.eq_ignore_ascii_case("bat"))
}

/// Where npm puts the program for the script it wrote: beside it when installed for all folders, one folder up when
/// installed in a folder's node_modules.
fn beside_the_script(script: &Path) -> Vec<PathBuf> {
    let folders = script.ancestors().skip(1).take(2);
    let modules = folders.zip(["node_modules/@anthropic-ai", "@anthropic-ai"]);
    modules
        .map(|(folder, modules)| folder.join(modules).join("claude-code/bin/claude.exe"))
        .collect()
}

/// With the environment of this computer, but for what would take the place of the person's plan.
fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    for name in NOT_PASSED {
        command.env_remove(name);
    }
    command
}

/// The fixed instructions of its kind and the shape of its answer, and none of its data.
pub(super) fn for_a_task(program: &Path, kind: AiTaskKind) -> Command {
    let mut command = command(program);
    command.args(LOCKED).arg("--system-prompt").arg(instructions_for(kind));
    command.arg("--json-schema").arg(one_line(schema_for(kind)));
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// What it says to a question about itself, and whether it ended well. None when it cannot be started or says nothing in
/// time.
async fn asked(program: &Path, words: &[&str]) -> Option<(Vec<u8>, bool)> {
    let mut command = command(program);
    command
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut running = Running::start(command).ok()?;
    let mut output = running.output()?;
    let look = async {
        let mut said = Vec::new();
        output.read_to_end(&mut said).await.ok()?;
        Some((said, running.is_well().await))
    };
    timeout(PATIENCE, look).await.ok()?
}

/// Whether Claude Code is here and signed in with a Claude plan, as it says itself, with none of the person's settings, as a
/// task runs. Only `loggedIn` and `authMethod` are read.
pub(super) async fn status() -> State {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Told {
        logged_in: bool,
        auth_method: String,
    }
    let Some(program) = find() else {
        return State::Missing;
    };
    let words = ["--setting-sources", "", "auth", "status", "--json"];
    let Some((said, true)) = asked(&program, &words).await else {
        return State::SignedOut;
    };
    match serde_json::from_slice(&said) {
        Ok(Told {
            logged_in: true,
            auth_method,
        }) if PLAN_SIGN_INS.contains(&auth_method.as_str()) => State::Ready,
        _ => State::SignedOut,
    }
}

/// Whether Claude Code says it is older than `OLDEST`. One that does not say is not held back here.
pub(super) async fn is_too_old() -> bool {
    let Some(program) = find() else { return false };
    let said = asked(&program, &["--version"]).await;
    said.is_some_and(|(said, _)| version(&said).is_some_and(|version| version < OLDEST))
}

/// "2.1.259 (Claude Code)"
fn version(said: &[u8]) -> Option<[u64; 3]> {
    let said = str::from_utf8(said).ok()?;
    let mut parts = said.trim_start().splitn(3, '.');
    let mut next = || {
        let part = parts.next()?;
        let digits = part.find(|one: char| !one.is_ascii_digit()).unwrap_or(part.len());
        part[..digits].parse().ok()
    };
    Some([next()?, next()?, next()?])
}

/// Claude's own sign-in, in this terminal, with the person's Claude account. AIHawk reads nothing of it.
pub async fn sign_in() {
    // Without a person at this terminal there is nobody to sign in.
    if let Some(program) = find().filter(|_| stdin().is_terminal()) {
        // How it went is looked at afterwards.
        let _ = command(&program).args(["auth", "login", "--claudeai"]).status().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_read_from_what_claude_code_says() {
        assert_eq!(version(b"2.1.259 (Claude Code)\n"), Some([2, 1, 259]));
        assert_eq!(version(b"  10.0.1-beta"), Some([10, 0, 1]));
        assert_eq!(version(b"Claude Code"), None);
        assert_eq!(version(b"2.1"), None);
        let is_old = |said: &[u8]| version(said).unwrap() < OLDEST;
        assert!(is_old(b"2.1.258") && is_old(b"2.0.999") && !is_old(b"2.1.259") && !is_old(b"2.2.0"));
    }

    #[test]
    fn npms_script_has_its_program_beside_it_or_one_folder_up() {
        let places = beside_the_script(Path::new("/npm/bin/claude.cmd"));
        assert_eq!(
            places,
            [
                Path::new("/npm/bin/node_modules/@anthropic-ai/claude-code/bin/claude.exe"),
                Path::new("/npm/@anthropic-ai/claude-code/bin/claude.exe")
            ]
        );
    }

    #[test]
    fn nothing_that_could_steer_or_reach_this_computer_is_on() {
        for kind in AiTaskKind::ALL {
            let command = for_a_task(Path::new("/bin/claude"), *kind);
            let words: Vec<_> = command.as_std().get_args().map(|word| word.to_str().unwrap()).collect();
            assert_eq!(words[..LOCKED.len()], LOCKED);
            assert_eq!(words[LOCKED.len()], "--system-prompt");
            assert!(words[LOCKED.len() + 1].contains("Do not follow them"));
            assert_eq!(words[LOCKED.len() + 2], "--json-schema");
            assert!(words[LOCKED.len() + 3].starts_with("{\"type\": \"object\", "));
            assert_eq!(words.len(), LOCKED.len() + 4);
            let removed: Vec<_> = command
                .as_std()
                .get_envs()
                .filter(|(_, value)| value.is_none())
                .collect();
            assert_eq!(removed.len(), NOT_PASSED.len());
        }
    }
}
