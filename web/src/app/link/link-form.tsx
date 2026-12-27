"use client";

import { type SubmitEvent, useState } from "react";
import { Alone, BIG_CODE, Decision, Rules } from "@/ui/alone";
import { Button, ButtonLink } from "@/ui/button";
import { Command } from "@/ui/copy";
import { cx } from "@/ui/cx";
import { Field, TextInput } from "@/ui/field";
import { Mark } from "@/ui/status";
import { useAct } from "@/ui/use-act";
import { findComputer } from "./actions";

// run.sh and run.ps1 start AIHawk without putting this command on the computer.
const INSTALL =
  'uv tool install --python 3.14 "aihawk @ https://github.com/feder-cr/Jobs_Applier_AI_Agent/archive/refs/heads/main.tar.gz"';

type Asked = Extract<Awaited<ReturnType<typeof findComputer>>, { ok: true }>["value"];

/** The code, then the computer it is for, and one yes. */
export function LinkForm({ email, plans, tooLate }: { email: string; plans: string; tooLate: boolean }) {
  const { busy, run } = useAct();
  const [problem, setProblem] = useState(tooLate ? "This code is too old or was used. Get a new one." : null);
  const [asked, setAsked] = useState<Asked | null>(null);
  const look = async (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    const code = String(new FormData(event.currentTarget).get("code"));
    const answer = await run(() => findComputer({ code }));
    if (answer.ok) setAsked(answer.value);
    else setProblem(answer.message);
  };
  if (asked) return <Confirm asked={asked} email={email} plans={plans} />;
  return (
    <Alone
      title="Link your computer"
      intro={
        <>
          <p>
            Run <code>aihawk link</code> in a terminal and type the code that it shows.
          </p>
          <p>From then on your {plans} plan can score jobs, fit your resume and propose answers, on that computer.</p>
        </>
      }
    >
      <form onSubmit={look} className="min-w-0">
        <Field label="Code" hint="It looks like K7M-4QXR." error={problem}>
          {(control) => (
            <TextInput
              {...control}
              name="code"
              required
              autoFocus
              autoComplete="off"
              autoCapitalize="characters"
              spellCheck={false}
              maxLength={12}
              className={cx(BIG_CODE, "pl-[0.14em]! uppercase tracking-[0.14em]")}
            />
          )}
        </Field>
        <Button look="main" size="lg" type="submit" busy={busy} className="mt-4 w-full">
          Go on
        </Button>
      </form>
      <p className="mt-7 mb-2 text-muted">If the terminal does not know aihawk, install the command first, with uv:</p>
      <Command>{INSTALL}</Command>
    </Alone>
  );
}

export function Confirm({
  asked: { code, device, place, minutes },
  email,
  plans,
}: {
  asked: Asked;
  email: string;
  plans: string;
}) {
  return (
    <Alone
      wide
      title={`Link ${device}?`}
      name={device}
      intro={
        <>
          <p>
            The code was made {minutes < 1 ? "less than a minute ago" : `${minutes} min ago`}
            {place && ` in ${place}`}.
          </p>
          <p>You are signed in as {email}.</p>
        </>
      }
    >
      <form method="post" action="/api/v1/link/approve">
        <Rules
          may={[
            "It gets",
            [
              "your resume, your contact details and where you may work",
              "the jobs you ask it to score",
              "the open questions of a company’s form",
            ],
          ]}
          never={["It can never", ["send or approve an application", "read your mail", "buy anything"]]}
        />
        <p className="mt-6 max-w-[60ch]">
          Your {plans} plan does the work there, and your sign-in to {plans} stays there: AIHawk never gets it. You can
          forget this computer under Your AI at any time.
        </p>
        <input type="hidden" name="code" value={code} />
        <Decision
          careful
          actions={
            <>
              <Button look="main" size="lg" type="submit">
                Link this computer
              </Button>
              <ButtonLink size="lg" href="/ai">
                Don’t link it
              </ButtonLink>
            </>
          }
        >
          Say yes only if you just ran <code>aihawk link</code> yourself. Nobody else has a reason to send you a code.
        </Decision>
      </form>
    </Alone>
  );
}

export function Linked({ plans }: { plans: string }) {
  return (
    <Alone title="Your computer is linked">
      <div className="flex gap-4">
        <Mark tone="done" className="size-7" />
        <p className="text-lg leading-snug">
          Go back to your terminal, which may ask you to sign in to {plans}. Leave <code>aihawk link</code> running
          while you want to use it here.
        </p>
      </div>
      <ButtonLink look="main" size="lg" href="/ai" className="mt-6">
        Go to Your AI
      </ButtonLink>
    </Alone>
  );
}
