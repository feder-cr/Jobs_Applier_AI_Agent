import { linkCommands } from "@/site/connect";
import { ButtonLink } from "@/ui/button";
import { Command } from "@/ui/copy";

/** Where each provider shows what a plan used, and lets the person limit it. */
export const USAGE = {
  chatgpt: "https://chatgpt.com/settings/usage",
  claude: "https://claude.ai/settings/usage",
};

const AFTER = {
  chatgpt: (
    <>
      Then it opens ChatGPT’s own sign-in in your browser, and you allow AIHawk to use your plan. The sign-in stays on
      that computer. AIHawk never gets it.
    </>
  ),
  claude: (
    <>
      It works with Claude Code on that computer, signed in to your Claude account by Anthropic’s own sign-in. Get{" "}
      <a href="https://code.claude.com/docs/en/setup" target="_blank" rel="noopener noreferrer" className="link">
        Claude Code
      </a>{" "}
      first if it is not there. AIHawk never reads or gets your sign-in, and gives Claude no tools: it only reads and
      answers.
    </>
  ),
};

/** One line in a terminal, a code typed here, and the plan's own sign-in over there. */
export function LinkSteps({ plan }: { plan: "chatgpt" | "claude" }) {
  const { installed, unix, windows } = linkCommands(plan);
  return (
    <ol className="grid max-w-[76ch] gap-5">
      <li>
        <p className="mb-2">
          On the computer that should do the work, run this in a terminal. It gets AIHawk’s terminal app first if it is
          not there.
        </p>
        <Command>{unix}</Command>
        <details className="mt-2 text-sm">
          <summary className="link w-fit cursor-pointer text-muted">On Windows, or with the app already there</summary>
          <p className="mt-3 mb-1.5">Windows, in PowerShell</p>
          <Command prompt={false}>{windows}</Command>
          <p className="mt-3 mb-1.5">The terminal app is there already</p>
          <Command>{installed}</Command>
        </details>
      </li>
      <li>
        <p className="mb-3">It shows a code. Type it here, and say yes to that computer.</p>
        <ButtonLink look="main" href="/link">
          Type the code
        </ButtonLink>
      </li>
      <li>
        <p>{AFTER[plan]}</p>
        <p className="mt-2 text-muted text-sm">
          Leave it running while you use AI here. It counts toward your plan’s own limits.{" "}
          <a href={USAGE[plan]} target="_blank" rel="noopener noreferrer" className="link text-ink">
            {plan === "chatgpt" ? "Manage usage" : "Your plan’s usage"}
          </a>
        </p>
      </li>
    </ol>
  );
}
