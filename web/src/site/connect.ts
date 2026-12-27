// The one place with the words people copy to use AIHawk from another app. The front page and /connect both read it.
import { SITE_URL } from "./config";

export const MCP_URL = `${SITE_URL}/mcp`;

/** Opens Claude's own dialog for adding a connector, filled in. */
export const CLAUDE_URL = `https://claude.ai/customize/connectors?${new URLSearchParams({
  modal: "add-custom-connector",
  connectorName: "AIHawk",
  connectorUrl: MCP_URL,
})}`;

const cursorConfig = Buffer.from(JSON.stringify({ url: MCP_URL })).toString("base64");
export const CURSOR_URL = `cursor://anysphere.cursor-deeplink/mcp/install?name=aihawk&config=${encodeURIComponent(cursorConfig)}`;

export const CLAUDE_CODE = `claude mcp add --transport http --scope user aihawk ${MCP_URL}\nclaude mcp login aihawk`;
/** It goes on to the sign-in by itself. */
export const CODEX = `codex mcp add aihawk --url ${MCP_URL}`;

const SCRIPTS = "https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main";
export const TERMINAL = `curl -LsSf ${SCRIPTS}/run.sh | sh`;
export const POWERSHELL = `irm ${SCRIPTS}/run.ps1 | iex`;

/** One line that gets the terminal app when it is not there yet, and links this computer with that plan. */
export const linkCommands = (plan: "chatgpt" | "claude") => ({
  installed: `aihawk link ${plan}`,
  unix: `curl -LsSf ${SCRIPTS}/run.sh | sh -s -- link ${plan}`,
  windows: `& ([scriptblock]::Create((irm ${SCRIPTS}/run.ps1))) link ${plan}`,
});

/** Something to say to an agent once it is connected. */
export const FIRST_WORDS =
  "Use AIHawk to find backend jobs in Berlin from the last week, tell me which five fit my resume best and why, and prepare those applications.";
