// Ways for a person to use their own Claude, ChatGPT, Codex or Cursor with AIHawk. A link is here only when the app
// documents it. Where there is none, people copy the words instead.
import { CLAUDE_CODE, CLAUDE_URL, CODEX, CURSOR_URL, MCP_URL } from "../site/connect";

/** To score jobs in an app that is connected. The app then reads the resume and the jobs through AIHawk itself. */
export const SCORE_WORDS =
  "Use AIHawk to score my 20 newest unscored jobs from 1 to 5 against my resume, and save the scores.";

/** What each app takes of a request in a link. */
const CLAUDE_TAKES = 14_000;
const CLAUDE_CODE_TAKES = 5000;

export const connectLinks = () => ({
  mcpUrl: MCP_URL,
  /** Opens Claude with the connector filled in. The person says yes there. */
  claude: { url: CLAUDE_URL },
  /** Two lines for a terminal. */
  claudeCode: { command: CLAUDE_CODE },
  codex: { command: CODEX },
  cursor: { url: CURSOR_URL },
  chatgpt: {
    url: "https://chatgpt.com/plugins",
    steps: [
      "Press the plus and choose Add custom MCP server.",
      `Name it AIHawk, choose OAuth, and paste ${MCP_URL}.`,
      "Confirm, create it as a plugin and install it.",
      "In a chat, type @AIHawk and what you are looking for.",
    ],
    /** OpenAI's own list. */
    plans: ["Business", "Enterprise", "Edu"],
  },
  score: handOff(SCORE_WORDS),
});

/**
 * Opens a connected app with a request filled in, which the person then sends themselves. Null when it is too long for a
 * link. Never put a resume or a job in it: links are kept in histories, and the app can read both through AIHawk.
 */
export function handOff(words: string) {
  const link = (address: string, takes: number) => {
    const asked = encodeURIComponent(words);
    return asked.length <= takes ? `${address}?q=${asked}` : null;
  };
  return {
    claudeDesktop: link("claude://claude.ai/new", CLAUDE_TAKES),
    claudeCode: link("claude-cli://open", CLAUDE_CODE_TAKES),
    copy: words,
  };
}
