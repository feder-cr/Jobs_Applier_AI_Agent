"use client";

import { type FormEvent, useCallback, useEffect, useRef, useState } from "react";
import type { SignInStarted } from "@/contract/schema";
import { startSignIn, verifySignIn } from "@/site/actions/sign-in";
import type { Refusal } from "@/site/answer";
import { afterSignIn } from "@/site/next-param";
import { Alone, BIG_CODE } from "@/ui/alone";
import { Button } from "@/ui/button";
import { cx } from "@/ui/cx";
import { Field, TextInput } from "@/ui/field";
import { Mark } from "@/ui/status";
import { useAct } from "@/ui/use-act";
import { takeEmail } from "./given";

const RESEND_AFTER = 45;
// A phone may drop this page while the person looks at their mail, so what the code belongs to is kept in the tab.
const KEPT = "aihawk-sign-in";

interface Started extends SignInStarted {
  email: string;
  at: number;
}

export function SignIn({ next, why }: { next: string; why: string | null }) {
  const [email, setEmail] = useState("");
  const [started, setStarted] = useState<Started | null>(null);
  const [problem, setProblem] = useState<Refusal | null>(null);
  const { busy, run } = useAct();

  useEffect(() => {
    const given = takeEmail();
    const kept = JSON.parse(sessionStorage.getItem(KEPT) ?? "null") as Started | null;
    if (kept && Date.now() - kept.at < kept.expiresInSeconds * 1000 && (!given || given === kept.email)) {
      setEmail(kept.email);
      setStarted(kept);
    } else if (given) {
      sessionStorage.removeItem(KEPT);
      setEmail(given);
    }
  }, []);

  const send = async (event?: FormEvent) => {
    event?.preventDefault();
    const answer = await run(() => startSignIn({ email }));
    setProblem(answer.ok ? null : answer);
    if (!answer.ok) return false;
    const now = { ...answer.value, email, at: Date.now() };
    sessionStorage.setItem(KEPT, JSON.stringify(now));
    setStarted(now);
    return true;
  };

  if (started) {
    const back = () => {
      sessionStorage.removeItem(KEPT);
      setStarted(null);
      setProblem(null);
    };
    return (
      <Code key={started.signInId} started={started} next={next} resend={send} resendProblem={problem} back={back} />
    );
  }
  return (
    <Alone
      title="Sign in with your email"
      intro={
        <>
          {why && <p>{why}</p>}
          <p>New here or coming back, it is the same: we send you a code.</p>
        </>
      }
    >
      <form onSubmit={send} noValidate>
        <Field label="Email" error={problem?.message}>
          {(control) => (
            <TextInput
              {...control}
              type="email"
              name="email"
              autoComplete="email"
              autoFocus
              required
              value={email}
              onChange={(event) => setEmail(event.target.value)}
              placeholder="you@example.com"
              className="h-12! px-4! text-[1.125rem]!"
            />
          )}
        </Field>
        <Button type="submit" look="main" size="lg" busy={busy} className="mt-4 w-full">
          Email me a code
        </Button>
        <div className="mt-7 grid gap-2 text-muted text-sm leading-snug">
          <p>
            Your resume, your details and your applications are kept by AIHawk, which fills in the companies’ forms for
            you.
          </p>
          <p>
            By going on you accept the{" "}
            <a href="/terms" target="_blank" rel="noopener" className="link text-ink">
              terms
            </a>{" "}
            and the{" "}
            <a href="/privacy" target="_blank" rel="noopener" className="link text-ink">
              privacy policy
            </a>
            .
          </p>
        </div>
      </form>
    </Alone>
  );
}

function Code({
  started,
  next,
  resend,
  resendProblem,
  back,
}: {
  started: Started;
  next: string;
  resend: () => Promise<boolean>;
  resendProblem: Refusal | null;
  back: () => void;
}) {
  const [code, setCode] = useState("");
  const [problem, setProblem] = useState<Refusal | null>(null);
  const [wait, setWait] = useState(RESEND_AFTER);
  const [signedIn, setSignedIn] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const { busy, run } = useAct();

  useEffect(() => {
    const tick = () => setWait(Math.max(0, Math.ceil(RESEND_AFTER - (Date.now() - started.at) / 1000)));
    tick();
    const timer = setInterval(tick, 1000);
    return () => clearInterval(timer);
  }, [started.at]);

  const verify = useCallback(
    async (digits: string) => {
      const answer = await run(() => verifySignIn({ signInId: started.signInId, code: digits }));
      if (answer.ok) {
        setSignedIn(true);
        sessionStorage.removeItem(KEPT);
        // A whole new page, so that nothing drawn for a visitor is kept for the person.
        window.location.assign(afterSignIn(next, answer.value.created));
        return;
      }
      setProblem(answer);
      setCode("");
      input.current?.focus();
    },
    [run, started.signInId, next],
  );

  const tries = problem?.extra.triesLeft;
  const words =
    problem && typeof tries === "number"
      ? `${problem.message} ${tries === 1 ? "One try left." : `${tries} tries left.`}`
      : (problem ?? resendProblem)?.message;
  return (
    <Alone
      title="Enter the code"
      intro={
        <p>
          We sent a code to <strong>{started.sentTo}</strong>. It works for {Math.round(started.expiresInSeconds / 60)}{" "}
          minutes.
        </p>
      }
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          if (code.length === 8) verify(code);
        }}
      >
        <Field label="Code" error={words}>
          {(control) => (
            <TextInput
              {...control}
              ref={input}
              name="code"
              inputMode="numeric"
              autoComplete="one-time-code"
              autoFocus
              readOnly={busy || signedIn}
              value={code}
              onChange={(event) => {
                const digits = event.target.value.replace(/\D/g, "").slice(0, 8);
                setCode(digits);
                setProblem(null);
                if (digits.length === 8) verify(digits);
              }}
              className={cx(BIG_CODE, "pl-[0.3em]! tracking-[0.3em]")}
            />
          )}
        </Field>
        <p role="status" className="mt-3 flex h-6 items-center gap-2">
          {(busy || signedIn) && (
            <>
              <Mark tone="working" className="stroke-ink" /> Signing you in
            </>
          )}
        </p>
        <div className="mt-3 flex flex-wrap items-center justify-between gap-x-6 border-rule border-t pt-4">
          <button type="button" onClick={back} className="link min-h-11">
            Use another email
          </button>
          <button
            type="button"
            disabled={wait > 0}
            onClick={resend}
            className="nums min-h-11 enabled:link disabled:text-muted"
          >
            {wait > 0 ? `Send it again in ${wait} s` : "Send it again"}
          </button>
        </div>
      </form>
    </Alone>
  );
}
