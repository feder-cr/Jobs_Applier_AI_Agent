//! Addresses and lines to copy that lead from one app to another. The front page, Your AI and Connect all read them here.
//! A link is here only when the app documents it. Where there is none, people copy the words instead.

use contract::AiPlan;
use std::fmt::Write;

pub const SITE_URL: &str = "https://aihawk.app";
pub const SUPPORT_EMAIL: &str = "help@aihawk.app";
pub const REPOSITORY_URL: &str = "https://github.com/feder-cr/Jobs_Applier_AI_Agent";
/// What the person types to have their data deleted.
pub const DELETE_WORDS: &str = "delete my data";

pub const MCP_URL: &str = "https://aihawk.app/mcp";
/// Opens Claude's own dialog for adding a connector, filled in. The person says yes there.
pub const CLAUDE_URL: &str = "https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName=AIHawk\
     &connectorUrl=https%3A%2F%2Faihawk.app%2Fmcp";
/// `{"url": MCP_URL}` in base64, as Cursor takes it.
pub const CURSOR_URL: &str = "cursor://anysphere.cursor-deeplink/mcp/install?name=aihawk\
     &config=eyJ1cmwiOiJodHRwczovL2FpaGF3ay5hcHAvbWNwIn0%3D";
pub const CLAUDE_CODE: &str = "claude mcp add --transport http --scope user aihawk https://aihawk.app/mcp\n\
     claude mcp login aihawk";
/// It goes on to the sign-in by itself.
pub const CODEX: &str = "codex mcp add aihawk --url https://aihawk.app/mcp";

const SCRIPTS: &str = "https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main";
pub const TERMINAL: &str =
    "curl -LsSf https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.sh | sh";
pub const POWERSHELL: &str = "irm https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.ps1 | iex";

/// One line that gets the terminal app when it is not there yet, and links this computer with that plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCommands {
    pub installed: String,
    pub unix: String,
    pub windows: String,
}

pub fn link_commands(plan: AiPlan) -> LinkCommands {
    let plan = plan.as_str();
    LinkCommands {
        installed: format!("aihawk link {plan}"),
        unix: format!("curl -LsSf {SCRIPTS}/run.sh | sh -s -- link {plan}"),
        windows: format!("& ([scriptblock]::Create((irm {SCRIPTS}/run.ps1))) link {plan}"),
    }
}

/// Something to say to an agent once it is connected.
pub const FIRST_WORDS: &str = "Use AIHawk to find backend jobs in Berlin from the last week, tell me which five fit my \
     resume best and why, and prepare those applications.";
/// To score jobs in an app that is connected. The app then reads the resume and the jobs through AIHawk itself.
pub const SCORE_WORDS: &str =
    "Use AIHawk to score my 20 newest unscored jobs from 1 to 5 against my resume, and save the scores.";

/// Opens a connected app with a request filled in, which the person then sends themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandOff {
    /// None when the words are too long for a link.
    pub claude_desktop: Option<String>,
    pub claude_code: Option<String>,
    pub copy: String,
}

/// Never put a resume or a job in it: links are kept in histories, and the app can read both through AIHawk.
pub fn hand_off(words: &str) -> HandOff {
    let asked = encoded(words);
    let link = |address: &str, takes: usize| (asked.len() <= takes).then(|| format!("{address}?q={asked}"));
    HandOff {
        claude_desktop: link("claude://claude.ai/new", 14_000),
        claude_code: link("claude-cli://open", 5000),
        copy: words.into(),
    }
}

/// A text as one part of an address, as `encodeURIComponent` writes it.
pub(crate) fn encoded(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            written.push(byte.into());
        } else {
            write!(written, "%{byte:02X}").expect("writing to a String does not fail");
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use base64::prelude::BASE64_STANDARD;
    use url::Url;

    fn asks(url: &str, name: &str) -> String {
        let url = Url::parse(url).unwrap();
        url.query_pairs().find(|(key, _)| key == name).unwrap().1.into_owned()
    }

    #[test]
    fn every_link_and_line_leads_to_the_one_address() {
        assert_eq!(MCP_URL, format!("{SITE_URL}/mcp"));
        assert_eq!(asks(CLAUDE_URL, "connectorUrl"), MCP_URL);
        let config = BASE64_STANDARD.decode(asks(CURSOR_URL, "config")).unwrap();
        assert_eq!(String::from_utf8(config).unwrap(), format!(r#"{{"url":"{MCP_URL}"}}"#));
        assert!([CLAUDE_CODE, CODEX].iter().all(|line| line.contains(MCP_URL)));
        assert!([TERMINAL, POWERSHELL].iter().all(|line| line.contains(SCRIPTS)));
        assert!(SCRIPTS.ends_with(&format!(
            "{}/main",
            REPOSITORY_URL.trim_start_matches("https://github.com")
        )));
    }

    #[test]
    fn a_computer_is_linked_with_the_plan_that_was_pressed() {
        let LinkCommands {
            installed,
            unix,
            windows,
        } = link_commands(AiPlan::Chatgpt);
        assert_eq!(installed, "aihawk link chatgpt");
        assert!(unix.ends_with("run.sh | sh -s -- link chatgpt"));
        assert!(windows.ends_with("run.ps1))) link chatgpt"));
    }

    #[test]
    fn hand_off_links_carry_the_words_alone_and_only_where_the_app_takes_them() {
        let score = hand_off(SCORE_WORDS);
        assert_eq!(score.copy, SCORE_WORDS);
        assert_eq!(asks(&score.claude_desktop.unwrap(), "q"), SCORE_WORDS);
        assert!(
            score
                .claude_code
                .unwrap()
                .starts_with("claude-cli://open?q=Use%20AIHawk%20to%20score")
        );
        let long = hand_off(&"a ".repeat(2000)); // 8,000 characters once written for a link
        assert_eq!((long.claude_code, long.claude_desktop.is_some()), (None, true));
    }
}
