"use client";

import { useRouter } from "next/navigation";
import { useEffect, useMemo, useState } from "react";
import { flushSync } from "react-dom";
import type { ResumeDocument, TailoredResume } from "@/contract/schema";
import { changeKey, changesBetween, withoutChanges } from "@/resume/changes";
import { approveResumeFor } from "@/site/actions/resume";
import type { Country } from "@/site/countries";
import { type Editing, tidied, withValue } from "@/site/resume-form";
import { plural } from "@/site/words";
import { Button, ButtonLink } from "@/ui/button";
import { Dialog } from "@/ui/dialog";
import { FieldError } from "@/ui/field";
import { type Hint, KeyLine, useKeys } from "@/ui/keys";
import { useReading } from "@/ui/reading";
import { CHANGE, Changes } from "@/ui/resume/changes";
import { focusSettled, ResumeDesk, Settled } from "@/ui/resume/desk";
import { ResumeForm } from "@/ui/resume/form";
import { PreviewPane, usePreview } from "@/ui/resume/preview";
import { Drawn } from "@/ui/signs";
import { Mark } from "@/ui/status";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";
import { DeleteTailored } from "../../tailored-list";

const HINTS: Hint[] = [
  ["j k", "next, previous change"],
  ["space", "take or leave it"],
  ["a", "approve"],
];

const NONE: ReadonlySet<string> = new Set();

interface Kept {
  /** Their own resume when they left. The names of changes mean something only against the same one. */
  own: string;
  proposal: ResumeDocument;
  dropped: ReadonlySet<string>;
  result: ResumeDocument;
}
/** What was changed here and not approved, for someone who looks at the job or another page and comes back. */
const kept = new Map<string, Kept>();

/** What their AI made of the resume for one job. The person takes each change or leaves it, and approves the whole. */
export function Tailored({
  made,
  own,
  countries,
  prepared,
}: {
  made: TailoredResume;
  /** Their own resume as it is now. */
  own: ResumeDocument;
  countries: Country[];
  /** There is an application to this job already, with the resume it was prepared with. */
  prepared: boolean;
}) {
  const { tellOthers } = useReading();
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const name = `${made.listingId} ${made.createdAt}`;
  const ownSays = JSON.stringify(own);
  const [left] = useState(() => kept.get(name));
  const isSame = left?.own === ownSays;
  const [proposal, setProposal] = useState(left ? (isSame ? left.proposal : left.result) : made.document);
  const [dropped, setDropped] = useState(left && isSame ? left.dropped : NONE);
  const [folds, setFolds] = useState<string[]>([]);
  const [approved, setApproved] = useState(made.state === "approved" ? JSON.stringify(made.document) : null);
  const [asking, setAsking] = useState<"approve" | "delete" | null>(null);
  const [trouble, setTrouble] = useState<string | null>(null);

  const changes = useMemo(() => changesBetween(own, proposal), [own, proposal]);
  const result = useMemo(() => withoutChanges(own, proposal, dropped), [own, proposal, dropped]);
  const editing: Editing = { document: result, unsure: [], open: folds };
  const { document } = tidied(editing);
  const says = JSON.stringify(document);
  const preview = usePreview(document, made.look);
  const isApproved = approved === says;
  const isTouched = says !== JSON.stringify(made.document) && !isApproved;
  const taken = changes.filter((change) => !dropped.has(changeKey(change))).length;
  const company = made.company ?? "this company";

  // What is changed here is kept when it is approved, and not before.
  useEffect(() => {
    if (isTouched) kept.set(name, { own: ownSays, proposal, dropped, result });
    else kept.delete(name);
  }, [isTouched, name, ownSays, proposal, dropped, result]);
  useEffect(() => {
    if (!isTouched) return;
    const ask = (event: BeforeUnloadEvent) => event.preventDefault();
    window.addEventListener("beforeunload", ask);
    return () => window.removeEventListener("beforeunload", ask);
  }, [isTouched]);

  const walk = (step: 1 | -1) => {
    const all = [...window.document.querySelectorAll<HTMLElement>(`[${CHANGE}]`)];
    const here = all.indexOf(window.document.activeElement as HTMLElement);
    const next = all[here < 0 && step < 0 ? all.length - 1 : Math.min(all.length - 1, Math.max(0, here + step))];
    next?.focus({ preventScroll: true });
    next?.scrollIntoView({ block: "center" });
  };
  const ask = (what: "approve" | "delete") => {
    setTrouble(null);
    setAsking(what);
  };
  useKeys({ j: () => walk(1), k: () => walk(-1), a: () => !isApproved && ask("approve") });

  const approve = async () => {
    const answer = await run(() => approveResumeFor({ listingId: made.listingId, document }));
    if (!answer.ok) return setTrouble(answer.message);
    flushSync(() => {
      setApproved(says);
      setAsking(null);
    });
    focusSettled();
    say(prepared ? "Approved." : `Approved. It goes with your application to ${company}.`);
    tellOthers();
  };

  const action = isApproved ? (
    <Settled>Approved for this job</Settled>
  ) : (
    <Button look="main" onClick={() => ask("approve")}>
      Approve
    </Button>
  );
  return (
    <>
      <ResumeDesk
        title={made.jobTitle ?? "Resume for one job"}
        editName="Changes"
        about={
          <div className="-mt-1 mb-5 grid gap-2 [overflow-wrap:anywhere]">
            <p className="flex flex-wrap items-center gap-x-5 gap-y-1">
              {made.company && <b>{made.company}</b>}
              {!isApproved && (
                <span className="flex items-center gap-2 text-wait">
                  <Mark tone="waiting" />
                  {approved ? "Changed since you approved it" : "Waits for your yes"}
                </span>
              )}
            </p>
            <p className="max-w-[62ch] text-pretty">
              {changes.length > 0
                ? `${plural(changes.length, "change")} from your own resume, ${taken === changes.length ? "all" : taken} taken. Untick what should stay as it was.`
                : "This version says the same as your own resume."}
            </p>
            {prepared && (
              <p className="max-w-[62ch] text-pretty">
                Your application to {company} is already prepared, and it keeps the resume it has. This version goes
                along only if you apply there again.
              </p>
            )}
          </div>
        }
        action={action}
        preview={() => <PreviewPane preview={preview} document={document} action={action} />}
      >
        <div>
          <Changes
            changes={changes}
            base={own}
            proposal={proposal}
            dropped={dropped}
            onTake={(key, take) =>
              setDropped((had) => new Set(take ? [...had].filter((one) => one !== key) : [...had, key]))
            }
            onWords={(path, text) => setProposal((had) => withValue(had, path, text))}
          />
          <details className="group border-rule border-t">
            <summary className="flex min-h-15 list-none items-center justify-between gap-4 hover:bg-hover [&::-webkit-details-marker]:hidden">
              <span className="display text-d4">Edit all of it</span>
              <Drawn sign="down" className="group-open:rotate-180" />
            </summary>
            <p className="pb-4">Only this version changes. Your own resume stays as it is.</p>
            <ResumeForm
              editing={editing}
              onEdit={(now) => {
                setFolds(now.open);
                if (now.document === result) return;
                setProposal(now.document);
                setDropped(NONE);
              }}
              countries={countries}
            />
          </details>
        </div>
        <p className="flex flex-wrap items-center gap-x-4 border-rule border-t pt-4">
          <ButtonLink href="/resume" look="quiet" className="-ml-1.5">
            Your own resume
          </ButtonLink>
          <Button look="quiet" onClick={() => ask("delete")}>
            Delete this version
          </Button>
        </p>
      </ResumeDesk>
      <Dialog
        open={asking === "approve"}
        onClose={() => setAsking(null)}
        title={`Approve it for ${company}?`}
        actions={
          <>
            <Button look="main" onClick={approve} busy={busy} disabled={!preview.current || preview.trouble !== null}>
              Approve
            </Button>
            <Button look="quiet" onClick={() => setAsking(null)} disabled={busy}>
              Keep reading
            </Button>
          </>
        }
      >
        <p>
          {prepared
            ? `The resume in the preview, with ${plural(taken, "change")}, is kept for a new application to ${company} for this job. The one already prepared keeps the resume it has.`
            : `The resume in the preview, with ${plural(taken, "change")}, goes with your application to ${company} for this job, and with no other.`}{" "}
          Nothing is sent now.
        </p>
        <p className="mt-2 text-muted">
          AIHawk checked what your AI wrote for names, numbers and claims that your resume does not have. It cannot
          notice every sentence that says too much, so read it as your own.
        </p>
        <div role="alert">
          {(trouble || preview.trouble) && <FieldError>{trouble ?? preview.trouble?.message}</FieldError>}
        </div>
      </Dialog>
      <DeleteTailored
        made={asking === "delete" ? { ...made, state: approved ? "approved" : "proposed" } : null}
        onClose={() => setAsking(null)}
        onDeleted={() => {
          router.push("/resume");
          router.refresh();
        }}
      />
      <KeyLine hints={HINTS} />
    </>
  );
}
