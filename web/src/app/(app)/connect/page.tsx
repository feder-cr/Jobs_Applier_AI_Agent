import type { Metadata } from "next";
import Link from "next/link";
import type { ReactNode } from "react";
import type { DeviceKey } from "@/contract/schema";
import { CLAUDE_CODE, CLAUDE_URL, CODEX, CURSOR_URL, FIRST_WORDS, MCP_URL, POWERSHELL, TERMINAL } from "@/site/connect";
import { person } from "@/site/session";
import { Rules } from "@/ui/alone";
import { buttonClass } from "@/ui/button";
import { Command, CopyButton } from "@/ui/copy";
import { Fold } from "@/ui/fold";
import { Page, Part, Top } from "@/ui/heading";
import { Mark } from "@/ui/status";
import { When } from "@/ui/when";

export const metadata: Metadata = {
  title: "Connect Claude, ChatGPT, Codex, Cursor or the terminal",
  description: "Use AIHawk from the app you have open already. Exact commands and links to connect it.",
  alternates: { canonical: "/connect" },
  // The rest of the app stays out of search engines. This page is for everyone.
  robots: { index: true, follow: true },
};

/** What each app calls itself when it is let in, or when it signs in by itself. */
const CALLED = {
  claude: /^Claude(?! Code)\b.*\(MCP\)$/i,
  claudeCode: /^Claude Code\b.*\(MCP\)$/i,
  chatgpt: /^(ChatGPT|OpenAI)\b.*\(MCP\)$/i,
  codex: /^Codex\b.*\(MCP\)$/i,
  cursor: /^Cursor\b.*\(MCP\)$/i,
  terminal: /^AIHawk terminal\b/,
};

export default async function ConnectPage() {
  // This page is as good without knowing what is connected, so nothing that goes wrong there keeps it from opening.
  const keys = await person()
    .then((me) => me?.keys() ?? [])
    .catch(() => []);
  const of = (app: keyof typeof CALLED) => keys.filter(({ device }) => CALLED[app].test(device));
  const says = (app: keyof typeof CALLED, where: string) => <Says where={where} keys={of(app)} />;
  return (
    <Page>
      <Top title="Connect the app you have open">
        <p className="min-w-0 flex-1 basis-96 text-pretty text-muted leading-snug">
          It runs on the plan you already pay for. The first time, it opens this site and asks you to sign in with your
          email.
        </p>
      </Top>
      <Fold
        id="claude"
        title="Claude"
        says={says("claude", "On the web, the desktop and your phone.")}
        open={of("claude").length === 0}
      >
        <a
          href={CLAUDE_URL}
          target="_blank"
          rel="noopener noreferrer"
          className={buttonClass({ look: of("claude").length === 0 ? "main" : "plain" })}
        >
          Connect to Claude
        </a>
        <Steps>
          <li>Claude opens with the name and the address filled in. Press Add.</li>
          <li>Press Connect, and sign in to AIHawk with your email.</li>
        </Steps>
        <Fine>
          Claude’s free plan takes one connector of this kind. On a Team or Enterprise plan, an owner adds it for
          everyone.
        </Fine>
      </Fold>
      <Fold id="claude-code" title="Claude Code" says={says("claudeCode", "Two lines for the terminal.")}>
        <Command>{CLAUDE_CODE}</Command>
        <Fine>
          Then ask for jobs in any folder. Over SSH, add <code className="whitespace-nowrap">--no-browser</code> to the
          second line.
        </Fine>
      </Fold>
      <Fold id="chatgpt" title="ChatGPT" says={says("chatgpt", "On the web.")}>
        <Steps>
          <li>
            Open{" "}
            <a href="https://chatgpt.com/plugins" target="_blank" rel="noopener noreferrer" className="link">
              chatgpt.com/plugins
            </a>
            , press the plus and choose Add custom MCP server.
          </li>
          <li>
            Name it AIHawk, choose OAuth, and paste this address:
            <div className="mt-2 mb-1.5 max-sm:-ml-6">
              <Command prompt={false}>{MCP_URL}</Command>
            </div>
          </li>
          <li>Confirm, create it as a plugin and install it.</li>
          <li>In a chat, type @AIHawk and what you are looking for.</li>
        </Steps>
        <Fine>
          OpenAI lists this for ChatGPT Business, Enterprise and Edu. If your plan does not show it, Codex below works
          with your ChatGPT sign-in.
        </Fine>
      </Fold>
      <Fold
        id="codex"
        title="Codex"
        says={says("codex", "The command line, the desktop app and the editor extension.")}
      >
        <Command>{CODEX}</Command>
        <Fine>They share one configuration, so this line is enough for all three.</Fine>
      </Fold>
      <Fold id="cursor" title="Cursor" says={says("cursor", "One button.")}>
        <a href={CURSOR_URL} target="_blank" rel="noopener noreferrer" className={buttonClass({})}>
          Add to Cursor
        </a>
        <Fine>Cursor opens and asks whether to install it. Say yes, then press Login beside AIHawk.</Fine>
      </Fold>
      <Fold id="terminal" title="The terminal app" says={says("terminal", "AIHawk itself, for the keyboard.")}>
        <div className="grid grid-cols-1 gap-4">
          <div>
            <p className="mb-1.5">macOS and Linux</p>
            <Command>{TERMINAL}</Command>
          </div>
          <div>
            <p className="mb-1.5">Windows, in PowerShell</p>
            <Command prompt={false}>{POWERSHELL}</Command>
          </div>
        </div>
        <Fine>The same line opens it again. It is the same account: what you start there shows up here.</Fine>
      </Fold>
      <Fold id="other" title="Something else" says="Any app that speaks MCP.">
        <Command prompt={false}>{MCP_URL}</Command>
        <Fine>Streamable HTTP, with OAuth. The app registers itself and sends you here to sign in.</Fine>
      </Fold>
      <Part id="say" title="Then say">
        <blockquote className="display max-w-[30em] text-balance text-d4 leading-tight">{FIRST_WORDS}</blockquote>
        <CopyButton text={FIRST_WORDS} name="Copy the words" className="mt-4" />
      </Part>
      {/* What an agent may do and what stays with the person. */}
      <Part id="rules" title="What it may do">
        <Rules
          may={[
            "An agent can",
            [
              "find jobs and score them against your resume",
              "have applications filled in for you to read",
              "propose answers and a resume made for one job",
              "read what companies wrote to your AIHawk inbox",
            ],
          ]}
          never={[
            "It can never",
            [
              "send an application: you do, after reading the form",
              "turn a proposed answer into yours",
              "buy a pack",
              "stay once you sign it out, under Account",
            ],
          ]}
        />
      </Part>
      <p className="border-rule border-t pt-5">
        For an AI that works on the pages here, go to{" "}
        <Link href="/ai" className="link">
          Your AI
        </Link>
        .
      </p>
    </Page>
  );
}

/** Where the app runs, and a tick once it has called. Before that, whether it was let in. Of several, the last one. */
function Says({ where, keys }: { where: string; keys: DeviceKey[] }) {
  if (keys.length === 0) return where;
  const last = keys
    .flatMap(({ lastUsedAt }) => lastUsedAt ?? [])
    .sort()
    .at(-1);
  return (
    <span className="flex flex-wrap items-center gap-x-4">
      {where}
      <b className="inline-flex items-center gap-1.5 text-ink">
        <Mark tone={last ? "done" : "unsure"} />
        {last ? (
          <span>
            Connected, used <When at={last} ago />
          </span>
        ) : (
          "Connected, not used yet"
        )}
      </b>
    </span>
  );
}

function Steps({ children }: { children: ReactNode }) {
  return <ol className="grid list-decimal grid-cols-1 gap-1.5 pl-6 not-first:mt-4">{children}</ol>;
}

function Fine({ children }: { children: ReactNode }) {
  return <p className="mt-3 max-w-[76ch] text-muted text-sm">{children}</p>;
}
