"use client";

import { useRouter } from "next/navigation";
import { type FormEvent, type ReactNode, useId, useState } from "react";
import type { ApplicationDetail } from "@/contract/schema";
import { answerQuestions } from "@/site/actions/applications";
import { answersFor, askedAs } from "@/site/questions";
import { isAnswer, type Value } from "@/site/review-form";
import { plural } from "@/site/words";
import { Button } from "@/ui/button";
import { cx } from "@/ui/cx";
import { FieldError } from "@/ui/field";
import { tellHawk } from "@/ui/mascot";
import { AnswerControl } from "@/ui/review/answer";
import { ASK, Ask } from "@/ui/review/ask";
import { Mark } from "@/ui/status";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";
import { useTellToGo } from "../beside";
import { SIDES } from "../frame";
import { Pane } from "../pane";
import { focusNextTitle } from "../title";

/** What the company asks that the resume and the details do not say. All of it goes at once. */
export function Questions({ app, head, children }: { app: ApplicationDetail; head: ReactNode; children: ReactNode }) {
  const { applicationId, questions } = app;
  const company = app.company ?? "The company";
  const id = useId();
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const [given, setGiven] = useState<ReadonlyMap<string, Value>>(new Map());
  const [wrong, setWrong] = useState<{ questionId?: string; message: string } | null>(null);

  const point = (questionId: string | undefined, message: string) => {
    setWrong({ questionId, message });
    const row = questions.findIndex((question) => question.questionId === questionId);
    document.getElementById(`${id}-${row}`)?.querySelector<HTMLElement>("input, select, textarea")?.focus();
  };
  const send = async (event: FormEvent) => {
    event.preventDefault();
    const ready = answersFor(questions, given);
    if ("missing" in ready) return point(ready.missing, "This one needs an answer.");
    const answer = await run(() => answerQuestions({ applicationId, ...ready }));
    if (answer.ok) {
      tellHawk("sent");
      say(`${company} gets your answers with the application.`);
    } else if (answer.code !== "not_waiting")
      return point(answer.extra.questionId as string | undefined, answer.message);
    focusNextTitle();
    router.refresh();
  };

  const answered = (questionId: string) => isAnswer(given.get(questionId) ?? null);
  const toGo = questions.filter(({ questionId }) => !answered(questionId)).length;
  useTellToGo(app, toGo, false);
  return (
    <form onSubmit={send} className="contents">
      <Pane
        label={`${plural(questions.length, "question")} from ${company}`}
        foot={
          <div data-foot className="@container border-rule border-t bg-ground">
            <div className={cx(SIDES, "py-3")}>
              {wrong && !wrong.questionId && (
                <div role="alert" className="mb-3">
                  <FieldError>{wrong.message}</FieldError>
                </div>
              )}
              <div className="flex items-center gap-4 sm:gap-5">
                <Button type="submit" look="main" busy={busy} className="min-h-12 max-sm:flex-1 @2xl:min-w-48">
                  Send the answers
                </Button>
                <p className="leading-snug">
                  <span
                    className={cx("flex items-center gap-2 whitespace-nowrap", toGo > 0 && "text-wait")}
                    aria-live="polite"
                  >
                    <Mark tone={toGo > 0 ? "waiting" : "done"} className="hidden @lg:block" />
                    {toGo > 0 ? `${plural(toGo, "answer")} to go` : "All answered"}
                  </span>
                  <span className="block text-muted text-sm">The application goes out with them.</span>
                </p>
              </div>
            </div>
          </div>
        }
      >
        {head}
        <div className="border-rule border-t">
          {questions.map((question, row) => {
            const { questionId, label, context } = question;
            const mistake = wrong?.questionId === questionId ? wrong.message : null;
            const waits = !answered(questionId);
            return (
              <fieldset
                key={questionId}
                id={`${id}-${row}`}
                aria-labelledby={`${id}-${row}-label`}
                className={cx(ASK, "border-b")}
              >
                <Ask id={`${id}-${row}-label`} sign={waits ? "waiting" : "done"} long={label.length > 90}>
                  {label}
                </Ask>
                {context && <p className="mt-1 text-muted max-md:pl-9">{context}</p>}
                <div className="mt-3">
                  <AnswerControl
                    field={askedAs(question)}
                    value={given.get(questionId) ?? null}
                    onChange={(value) => {
                      setGiven((had) => new Map(had).set(questionId, value));
                      if (mistake) setWrong(null);
                    }}
                    labelId={`${id}-${row}-label`}
                    describedBy={mistake ? `${id}-${row}-error` : undefined}
                    invalid={mistake !== null}
                  />
                </div>
                {mistake && <FieldError id={`${id}-${row}-error`}>{mistake}</FieldError>}
              </fieldset>
            );
          })}
        </div>
        {children}
      </Pane>
    </form>
  );
}
