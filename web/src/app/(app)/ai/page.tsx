import type { Metadata } from "next";
import Link from "next/link";
import { connectLinks } from "@/ai-tasks/links";
import { appsIn, nameOf } from "@/site/ai-work";
import { requirePerson } from "@/site/session";
import { HandOff } from "@/ui/ai-parts";
import { ButtonLink, buttonClass } from "@/ui/button";
import { Command } from "@/ui/copy";
import { Trouble } from "@/ui/empty";
import { Fold } from "@/ui/fold";
import { Page, Part, Top } from "@/ui/heading";
import { Kbd } from "@/ui/keys";
import { Live } from "@/ui/live";
import { Mark } from "@/ui/status";
import { When } from "@/ui/when";
import { Computers } from "./computers";
import { AddKey, KeyDesk, Keys } from "./keys";
import { Row } from "./row";

export const metadata: Metadata = { title: "Your AI" };

export default async function AiPage({ searchParams }: PageProps<"/ai">) {
  const me = await requirePerson();
  const [status, devices, { openrouter }] = await Promise.all([me.ai.status(), me.keys(), searchParams]);
  const { active, keys, computers, chatgptPlanOffered } = status;
  const { claude, chatgpt, score } = connectLinks();
  const apps = appsIn(devices);
  const connected = keys.length + computers.length + apps.length > 0;
  const working = computers.find((one) => active === "chatgpt_plan" && one.online && one.chatgpt === "ready");
  const stopped = keys.some((key) => key.provider === active && key.problem);
  const title = stopped
    ? "Your AI needs you"
    : active
      ? `Your AI is ${nameOf(active).replace(/^Your/, "your")}`
      : apps.length > 0
        ? "Your AI works in its own app"
        : "Bring your own AI";
  return (
    <KeyDesk>
      <Page>
        <Live
          version={JSON.stringify([active, computers.map((one) => [one.online, one.chatgpt])])}
          moving={computers.length > 0}
        />
        <Top title={title}>
          <p className="min-w-0 flex-1 basis-96 text-pretty text-muted leading-snug">
            It scores jobs against your resume, fits your resume to a job and proposes answers. Finding jobs and
            applying work without one. You pay for it where you do already, and nothing extra here.
          </p>
        </Top>
        <BackFromOpenRouter
          result={openrouter}
          works={keys.some(({ provider, problem }) => provider === "openrouter" && !problem)}
        />
        {connected && (
          <Part id="connected" title="Connected now">
            {active === null && (
              <p className="mb-3">
                The buttons on this website have no AI yet.{" "}
                {computers.length > 0 && "Your computer is not ready for it. "}
                <a href="#key" className="link">
                  Add a key
                </a>
              </p>
            )}
            <ul className="-my-3 divide-y divide-rule">
              <Computers computers={computers} offered={chatgptPlanOffered} works={working?.computerId} />
              <Keys keys={keys} active={active} />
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
            {(apps.length > 0 || keys.length + computers.length > 1) && (
              <p className="mt-5 text-muted text-sm">
                {keys.length + computers.length > 1 && (
                  <>
                    {computers.length > 0 && "A linked computer goes first while it is on. "}
                    {keys.length > 1 && "Of several keys, the one you added last does the work. "}
                  </>
                )}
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
            id="key"
            title="A key"
            says="It works right here, on this website. The provider bills you for what is used."
            open={active === null || stopped}
          >
            <AddKey keys={keys} first={active === null} />
          </Fold>
          <Fold
            id="claude"
            title="Your Claude plan"
            says="It counts toward your plan. Claude does the work in its own apps."
          >
            <p className="max-w-[68ch]">
              Anthropic does not let other websites run on a Claude plan. So Claude reads the jobs and your resume
              through AIHawk, over there, and its scores, answers and resumes come back to these pages.
            </p>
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
            id="chatgpt"
            title="Your ChatGPT plan"
            says={
              chatgptPlanOffered
                ? "It counts toward your plan’s own limits. AIHawk takes nothing for this, with or without a pack."
                : "It works on your own computer, where your sign-in stays."
            }
          >
            {chatgptPlanOffered ? (
              <>
                <p className="max-w-[68ch]">
                  Run this on a computer that has AIHawk’s terminal app. While it runs, your plan does the work that you
                  ask for on this website. AIHawk never gets your sign-in.
                </p>
                <div className="mt-4">
                  <Command>aihawk link</Command>
                </div>
                <div className="mt-4 flex flex-wrap items-center gap-x-5 gap-y-3">
                  <ButtonLink href="/link">Type the code it shows</ButtonLink>
                  <Link href="/connect#terminal" className="link">
                    Get the terminal app
                  </Link>
                  <a
                    href="https://chatgpt.com/settings/usage"
                    target="_blank"
                    rel="noopener noreferrer"
                    className="link"
                  >
                    Your plan’s limits
                  </a>
                </div>
              </>
            ) : (
              <>
                <p>This website does not run on a ChatGPT plan. These do, with your own sign-in.</p>
                <ul className="mt-3 grid max-w-[76ch] gap-2">
                  <li>
                    <b>Codex.</b> One command connects it.{" "}
                    <Link href="/connect#codex" className="link">
                      Copy it
                    </Link>
                  </li>
                  <li>
                    <b>AIHawk’s terminal app.</b> Press <Kbd>e</Kbd>, choose Scores and sign in with ChatGPT. The
                    sign-in stays on your computer, and the scores show up here too.{" "}
                    <Link href="/connect#terminal" className="link">
                      Get the terminal app
                    </Link>
                  </li>
                  <li>
                    <b>ChatGPT on the web.</b> OpenAI lists this for{" "}
                    {new Intl.ListFormat("en-US").format(chatgpt.plans)} plans.{" "}
                    <Link href="/connect#chatgpt" className="link">
                      Step by step
                    </Link>
                  </li>
                </ul>
              </>
            )}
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
    </KeyDesk>
  );
}

/** How it went over there. The address stays when things change here later, so it does not have the last word. */
function BackFromOpenRouter({ result, works }: { result?: string | string[]; works: boolean }) {
  if (result === "failed" && !works) {
    return (
      <div className="mb-4 max-w-[43rem]">
        <Trouble message="OpenRouter gave AIHawk no key that works. Try again, or make a key there and paste it below." />
      </div>
    );
  }
  if (result !== (works ? "connected" : "cancelled")) return null;
  const connected = result === "connected";
  return (
    <p role="status" className="mb-4 flex items-start gap-2.5">
      <Mark tone={connected ? "done" : "never"} className="stroke-ink" />
      <span>
        {connected ? (
          <>
            <strong>OpenRouter is connected.</strong>{" "}
            <Link href="/jobs" className="link">
              Score your jobs
            </Link>
          </>
        ) : (
          "You left OpenRouter before it was done, so nothing changed here."
        )}
      </span>
    </p>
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
      answer. Each press costs you a little with your provider, or counts toward your plan. AIHawk adds nothing to that.
    </p>
  </>
);
