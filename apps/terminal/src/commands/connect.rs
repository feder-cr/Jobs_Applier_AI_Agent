//! The other ways in: a coding agent that does the same on its own.

use crate::ending::{End, Exit, Failure};
use crate::json::pretty;
use crate::screen::{confirm, is_attended, note, out};
use crate::session::door;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::json;
use tokio::process::Command;

/// One agent, or all of them.
pub async fn run(agent: Option<&str>) -> Result<(), End> {
    let address = format!("{}/mcp", door(None)?.site());
    let is_asked = |name| agent.is_none_or(|agent| agent == name);
    if is_asked("claude") {
        claude(&address, agent.is_some()).await?;
    }
    if is_asked("codex") {
        note("Codex:");
        out(&format!("codex mcp add aihawk --url {address}\ncodex mcp login aihawk"))?;
    }
    if is_asked("cursor") {
        cursor(&address)?;
    }
    Ok(())
}

async fn claude(address: &str, may_run: bool) -> Result<(), End> {
    note("Claude Code:");
    let words = [
        "mcp",
        "add",
        "--transport",
        "http",
        "--scope",
        "user",
        "aihawk",
        address,
    ];
    let shown = shlex::try_join(["claude"].into_iter().chain(words));
    out(&shown.map_err(|_| Failure::new("AIHAWK_API is no address."))?)?;
    // Its whole path: on Windows it may be a claude.cmd, which is not found by the name alone.
    let program = may_run.then(|| which::which("claude").ok()).flatten();
    if let Some(program) = program
        && (!is_attended() || confirm("Run it now?", true).await?)
    {
        let ran = Command::new(program).args(words).status().await;
        let ran =
            ran.map_err(|_| Failure::new("AIHawk could not start Claude Code. Run the command above yourself."))?;
        if !ran.success() {
            return Err(End::Quietly(Exit::Failed));
        }
    }
    note("Then type /mcp in Claude Code to sign in.");
    Ok(())
}

fn cursor(address: &str) -> Result<(), End> {
    let server = json!({ "url": address });
    let config = BASE64_STANDARD.encode(crate::json::one_line(&server));
    let config = utf8_percent_encode(&config, NON_ALPHANUMERIC);
    note("Cursor: open this address, or put the lines after it in ~/.cursor/mcp.json:");
    out(&format!(
        "cursor://anysphere.cursor-deeplink/mcp/install?name=aihawk&config={config}"
    ))?;
    out(&pretty(&json!({ "mcpServers": { "aihawk": server } })))
}
