import Link from "next/link";
import type { handOff } from "@/ai-tasks/links";
import { buttonClass } from "./button";
import { CopyButton } from "./copy";
import { Trouble } from "./empty";

/** Why the person's AI did not do it, with the way to where they mend it. Without a resume, that is what is missing. */
export function AiTrouble({ message, noResume }: { message: string; noResume?: boolean }) {
  return (
    <Trouble message={message}>
      <Link href={noResume ? "/profile" : "/ai"} className="link">
        {noResume ? "Add your resume" : "Look at Your AI"}
      </Link>
    </Trouble>
  );
}

/** Opens the person's own Claude with a request typed in. What one says to an AI stands in the serif everywhere. */
export function HandOff({ to }: { to: ReturnType<typeof handOff> }) {
  return (
    <div>
      <blockquote className="display max-w-[30em] text-balance text-d4 leading-tight">{to.copy}</blockquote>
      <div className="mt-4 flex flex-wrap items-center gap-x-4 gap-y-3">
        {to.claudeDesktop && (
          <a href={to.claudeDesktop} className={buttonClass({})}>
            Open Claude
          </a>
        )}
        {to.claudeCode && (
          <a href={to.claudeCode} className={buttonClass({})}>
            Open Claude Code
          </a>
        )}
        <CopyButton text={to.copy} name="Copy the words" />
      </div>
      <p className="mt-3 max-w-[62ch] text-muted text-sm leading-snug">
        It opens the app on this computer with these words typed in, and you press send. On the web or a phone, copy
        them into a chat.
      </p>
    </div>
  );
}
