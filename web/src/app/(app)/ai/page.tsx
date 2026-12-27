import type { Metadata } from "next";
import Link from "next/link";
import { connectLinks } from "@/ai-tasks/links";
import { appsIn, nameOf, offeredWords } from "@/site/ai-work";
import { requirePerson } from "@/site/session";
import { HandOff } from "@/ui/ai-parts";
import { buttonClass } from "@/ui/button";
import { Fold } from "@/ui/fold";
import { Page, Part, Top } from "@/ui/heading";
import { Kbd } from "@/ui/keys";
import { Live } from "@/ui/live";
import { When } from "@/ui/when";
import { Computers } from "./computers";
import { LinkSteps, USAGE } from "./link-steps";
import { Row } from "./row";

export const metadata: Metadata = { title: "Your AI" };

export default async function AiPage() {
  const me = await requirePerson();
  const [status, devices] = await Promise.all([me.ai.status(), me.keys()]);
  const { active, computers, offered } = status;
  const { claude, chatgpt, score } = connectLinks();
  const apps = appsIn(devices);
  const connected = computers.length + apps.length > 0;
  const working = computers.find(({ online, state, plan }) => online && state === "ready" && offered[plan]);
  const title = active
    ? `Your AI is ${nameOf(active).replace(/^Your/, "your")}`
    : computers.length > 0 && (offered.chatgpt || offered.claude)
      ? "Your AI waits for your computer"
      : apps.length > 0
        ? "Your AI works in its own app"
        : "Bring your own AI";
  const plans = offeredWords(offered);
  return (
    <Page>
      <Live
        version={JSON.stringify([active, computers.map((one) => [one.online, one.plan, one.state])])}
        moving={computers.length > 0}
      />
      <Top title={title}>
        <p className="min-w-0 flex-1 basis-96 text-pretty text-muted leading-snug">
          It scores jobs against your resume, fits your resume to a job and proposes answers. Finding jobs and applying
          work without one. It is the {plans || "Claude or ChatGPT"} plan you pay for already, and AIHawk takes nothing
          for it.
        </p>
      </Top>
      {connected && (
        <Part id="connected" title="Connected now">
          {active === null && (offered.chatgpt || offered.claude) && (
            <p className="mb-3">
              The buttons on this website have no AI yet.{" "}
              {computers.length > 0 && <>Run aihawk link on your computer, and leave it running. </>}
            </p>
          )}
          <ul className="-my-3 divide-y divide-rule">
            <Computers computers={computers} offered={offered} works={working?.computerId} />
            {apps.map(({ keyId, name, lastUsedAt }) => (
              <Row key={keyId} tone={lastUsedAt ? "done" : "unsure"} name={name}>
                Works in its own app,{" "}
                {lastUsedAt ? (
                  <>
                    used <When at={lastUsedAt} ago />
                  </>
                ) : (
                  "not used yet"
                )}
              </Row>
            ))}
          </ul>
          {working?.plan === "chatgpt" && (
            <p className="mt-5 text-muted text-sm">
              Using ChatGPT plan.{" "}
              <a href={USAGE.chatgpt} target="_blank" rel="noopener noreferrer" className="link text-ink">
                Manage usage
              </a>
            </p>
          )}
          {(apps.length > 0 || computers.length > 1) && (
            <p className="mt-5 text-muted text-sm">
              {computers.length > 1 && "Of several computers, the one that asked for work last does it. "}
              {apps.length > 0 && (
                <>
                  Sign an app out under{" "}
                  <Link href="/account" className="link text-ink">
                    Account
                  </Link>
                  .
                </>
              )}
            </p>
          )}
        </Part>
      )}
      <div className="border-rule border-b">
        <Fold
          id="chatgpt"
          title="Your ChatGPT plan"
          says={
            offered.chatgpt
              ? "It works on your computer, where your sign-in stays. AIHawk takes nothing for it, with or without a pack."
              : "It works on your own computer, where your sign-in stays."
          }
          open={active === null && offered.chatgpt && !offered.claude}
        >
          {offered.chatgpt ? (
            <LinkSteps plan="chatgpt" />
          ) : (
            <>
              <p>This website does not take work from a ChatGPT plan yet. These do, with your own sign-in.</p>
              <ul className="mt-3 grid max-w-[76ch] gap-2">
                <li>
                  Codex. One command connects it.{" "}
                  <Link href="/connect#codex" className="link">
                    Copy it
                  </Link>
                </li>
                <li>
                  AIHawk’s terminal app. Press <Kbd>e</Kbd>, choose Scores and continue with ChatGPT. The sign-in stays
                  on your computer, and the scores show up here too.{" "}
                  <Link href="/connect#terminal" className="link">
                    Get the terminal app
                  </Link>
                </li>
                <li>
                  ChatGPT on the web. OpenAI lists this for {new Intl.ListFormat("en-US").format(chatgpt.plans)} plans.{" "}
                  <Link href="/connect#chatgpt" className="link">
                    Step by step
                  </Link>
                </li>
              </ul>
            </>
          )}
        </Fold>
        <Fold
          id="claude"
          title="Your Claude plan"
          says={
            offered.claude
              ? "Claude Code on your computer does the work, signed in by you. AIHawk never gets that sign-in."
              : "It counts toward your plan. Claude does the work in its own apps."
          }
          open={active === null && offered.claude && !offered.chatgpt}
        >
          {offered.claude ? (
            <>
              <LinkSteps plan="claude" />
              <h3 className="mt-7 mb-2">Or in Claude’s own apps</h3>
            </>
          ) : (
            <p className="max-w-[68ch]">
              This website does not take work from a Claude plan yet. So Claude reads the jobs and your resume through
              AIHawk, over there, and its scores, answers and resumes come back to these pages.
            </p>
          )}
          <div className="mt-4 flex flex-wrap items-center gap-x-5 gap-y-3">
            <a href={claude.url} target="_blank" rel="noopener noreferrer" className={buttonClass({})}>
              Connect to Claude
            </a>
            <p className="max-w-[60ch] text-muted text-sm leading-snug">
              Claude opens with AIHawk filled in. Press Add, then Connect, and allow it here.{" "}
              <Link href="/connect#claude-code" className="link whitespace-nowrap text-ink">
                Or in Claude Code
              </Link>
            </p>
          </div>
          <h3 className="mt-6 mb-2">Once it is connected, ask Claude</h3>
          <HandOff to={score} />
        </Fold>
        <Fold
          id="gets"
          title="What it gets, and when"
          says="Nothing goes to your AI until you press the button for it."
        >
          <Gets />
        </Fold>
      </div>
      <p className="mt-5 max-w-[110ch] text-pretty">
        The other way around, AIHawk also works in Claude, ChatGPT, Codex, Cursor and the terminal.{" "}
        <Link href="/connect" className="link">
          Connect an app
        </Link>
      </p>
    </Page>
  );
}

const SENT = [
  ["Score jobs", "The text of your resume, and the jobs.", "A score from 1 to 5, and why."],
  [
    "Tailor resume",
    "Your resume without your name and contact, and the job.",
    "A version of it for that job, which goes along only once you approve it.",
  ],
  [
    "Draft the open answers",
    "Your resume, your details, and the open questions of the form.",
    "Answers with where each comes from, for you to use or not.",
  ],
];

const Gets = () => (
  <>
    <table className="w-full max-w-[76ch] text-left align-top [&_:is(td,th)]:block sm:[&_:is(td,th)]:table-cell sm:[&_:is(td,th)]:pr-6 sm:[&_:is(td,th)]:pb-3 sm:[&_:is(td,th)]:align-top">
      <thead className="text-muted text-sm max-sm:sr-only">
        <tr>
          <th scope="col">You press</th>
          <th scope="col">It reads</th>
          <th scope="col">You get</th>
        </tr>
      </thead>
      <tbody>
        {SENT.map(([press, reads, gives]) => (
          <tr key={press} className="max-sm:mb-4 max-sm:block">
            <th scope="row" className="sm:whitespace-nowrap">
              {press}
            </th>
            <td>
              <span className="text-muted sm:hidden">It reads </span>
              {reads}
            </td>
            <td>
              <span className="text-muted sm:hidden">You get </span>
              {gives}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
    <p className="mt-2 max-w-[76ch] text-muted">
      AIHawk leaves out the questions it recognizes as being about pay, your health or who you are. Those are yours to
      answer. Your computer sends the rest to OpenAI or Anthropic, under your own account, and each press counts toward
      your plan. AIHawk adds nothing to that.
    </p>
  </>
);
