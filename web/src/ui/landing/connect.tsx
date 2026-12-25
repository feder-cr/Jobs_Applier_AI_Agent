import Link from "next/link";
import { CLAUDE_CODE, CLAUDE_URL, CODEX, CURSOR_URL, TERMINAL } from "@/site/connect";
import { Command } from "../copy";
import { cx } from "../cx";
import { LandingPart, THREE } from "./part";

const TYPED = [
  ["The terminal", TERMINAL],
  ["Claude Code", CLAUDE_CODE],
  ["Codex", CODEX],
] as const;

/** AIHawk without this website: from an agent, or from its own terminal app. */
export function Connect() {
  const way = "link flex min-h-9 items-center pointer-coarse:min-h-11";
  return (
    <LandingPart
      id="terminal"
      title="Or ask the app you already use."
      text="Connect AIHawk to Claude, ChatGPT, Codex or Cursor and say what you are looking for. They find, compare and prepare. Sending stays with you, on the form."
    >
      <dl>
        {TYPED.map(([name, command]) => (
          <div
            key={name}
            className={cx("border-rule border-t py-4 first:border-t-0 first:pt-0", THREE, "@xl:items-baseline")}
          >
            <dt>{name}</dt>
            {/* No box around it here: the lines are enough. */}
            <dd className="col-span-2 *:border-0 *:p-0 @max-xl:mt-2">
              <Command>{command}</Command>
            </dd>
          </div>
        ))}
      </dl>
      <div className="mt-4 flex flex-wrap gap-x-7">
        <a href={CLAUDE_URL} target="_blank" rel="noopener noreferrer" className={way}>
          Connect to Claude
        </a>
        <a href={CURSOR_URL} className={way}>
          Add to Cursor
        </a>
        <Link href="/connect#chatgpt" className={way}>
          Add to ChatGPT
        </Link>
        <Link href="/connect" className={way}>
          Every app, step by step
        </Link>
      </div>
    </LandingPart>
  );
}
