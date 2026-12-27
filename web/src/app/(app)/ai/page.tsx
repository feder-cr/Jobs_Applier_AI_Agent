import type { Metadata } from "next";
import Link from "next/link";
import { connectLinks } from "@/ai-tasks/links";
import type { AiPlan, AiStatus } from "@/contract/schema";
import { appsIn, bothPlansWork, nameOf, PLAN_NAMES } from "@/site/ai-work";
import { linkCommands } from "@/site/connect";
import { requirePerson } from "@/site/session";
import { buttonClass } from "@/ui/button";
import { Fold } from "@/ui/fold";
import { Page, Part, Top } from "@/ui/heading";
import { Live } from "@/ui/live";
import { When } from "@/ui/when";
import { Computers } from "./computers";
import { ConnectPlan } from "./connect-plan";
import { Row } from "./row";

export const metadata: Metadata = { title: "Your AI" };

/** Where each provider shows what a plan used, and lets the person limit it. */
const USAGE: Record<AiPlan, string> = {
  chatgpt: "https://chatgpt.com/settings/usage",
  claude: "https://claude.ai/settings/usage",
};

const SAYS: Record<AiPlan, string> = {
  chatgpt: "Your ChatGPT plan does the work on your computer. AIHawk never sees your sign-in.",
  claude: "Your Claude plan does the work, in Claude Code on your computer. AIHawk never sees your sign-in.",
};

export default async function AiPage() {
  const me = await requirePerson();
  const [status, devices] = await Promise.all([me.ai.status(), me.keys()]);
  const { active, computers, offered } = status;
  const apps = appsIn(devices);
  const connected = computers.length + apps.length > 0;
  const working = computers.find(({ online, state, plan }) => online && state === "ready" && offered[plan]);
  const title = active
    ? `Your AI is ${nameOf(active).replace(/^Your/, "your")}`
    : computers.length > 0 && (offered.chatgpt || offered.claude)
      ? "Your AI waits for your computer"
      : "Bring your own AI";
  return (
    <Page>
      <Live
        version={JSON.stringify([active, computers.map((one) => [one.online, one.plan, one.state])])}
        moving={computers.length > 0}
      />
      <Top title={title}>
        <p className="min-w-0 flex-1 basis-96 text-pretty text-muted leading-snug">
          It scores jobs, fits your resume to one and drafts answers, on the plan you already pay for. AIHawk takes
          nothing for it.
        </p>
      </Top>
      {connected && (
        <Part id="connected" title="Connected now">
          <Computers computers={computers} offered={offered} works={working?.computerId}>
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
          </Computers>
          {(working || apps.length > 0) && (
            <p className="mt-5 flex flex-wrap gap-x-5 gap-y-1 text-muted text-sm">
              {working && (
                <span>
                  Using {PLAN_NAMES[working.plan]} plan.{" "}
                  {bothPlansWork(status) && "With both plans connected, the computer you linked last does the work. "}
                  <a href={USAGE[working.plan]} target="_blank" rel="noopener noreferrer" className="link text-ink">
                    Manage usage
                  </a>
                </span>
              )}
              {apps.length > 0 && (
                <span>
                  Sign an app out under{" "}
                  <Link href="/account" className="link text-ink">
                    Account
                  </Link>
                  .
                </span>
              )}
            </p>
          )}
        </Part>
      )}
      <div className="grid border-rule border-t lg:grid-cols-2 lg:divide-x lg:divide-rule">
        {(["chatgpt", "claude"] as const).map((plan) => (
          <Plan key={plan} plan={plan} offered={offered} has={computers.some((one) => one.plan === plan)} />
        ))}
      </div>
      <div className="border-rule border-y">
        <Fold
          id="gets"
          title="What it gets, and when"
          says="Nothing goes to your AI until you press the button for it."
        >
          <Gets />
        </Fold>
      </div>
      <p className="mt-5 max-w-[110ch] text-pretty text-muted">
        AIHawk also works inside Claude, ChatGPT, Codex and Cursor.{" "}
        <Link href="/connect" className="link text-ink">
          Connect an app
        </Link>
      </p>
    </Page>
  );
}

/** One plan: its name, one line, one big button. */
function Plan({ plan, offered, has }: { plan: AiPlan; offered: AiStatus["offered"]; has: boolean }) {
  const name = PLAN_NAMES[plan];
  const { claude } = connectLinks();
  return (
    <section
      id={plan}
      className="flex flex-col items-start max-lg:border-rule max-lg:border-b max-lg:last:border-b-0 py-8 lg:px-8 lg:first:pl-0"
    >
      <h2 className="display text-d2">{name}</h2>
      {offered[plan] ? (
        <>
          <p className="mt-3 mb-7 max-w-[44ch] flex-1 text-lg text-muted leading-snug">{SAYS[plan]}</p>
          <ConnectPlan plan={plan} lines={linkCommands(plan)} again={has} />
        </>
      ) : plan === "claude" ? (
        <>
          <p className="mt-3 mb-7 max-w-[44ch] flex-1 text-lg text-muted leading-snug">
            Claude reads your jobs and resume through AIHawk, in Claude’s own apps.
          </p>
          <a href={claude.url} target="_blank" rel="noopener noreferrer" className={buttonClass({ size: "lg" })}>
            Connect to Claude
          </a>
        </>
      ) : (
        <>
          <p className="mt-3 mb-7 max-w-[44ch] flex-1 text-lg text-muted leading-snug">
            In Codex, or in AIHawk’s terminal app, with your own sign-in.
          </p>
          <Link href="/connect#codex" className={buttonClass({ size: "lg" })}>
            Connect an app
          </Link>
        </>
      )}
    </section>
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
