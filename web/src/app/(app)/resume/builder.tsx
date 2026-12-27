"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import type { Profile, ResumeDraft } from "@/contract/schema";
import { fileNameFor } from "@/resume/document";
import { readResumeAgain, saveResume, sendWithApplications, startFromUpload } from "@/site/actions/resume";
import type { Country } from "@/site/countries";
import { type Editing, tidied } from "@/site/resume-form";
import { plural } from "@/site/words";
import { Button } from "@/ui/button";
import { cx } from "@/ui/cx";
import { Dialog } from "@/ui/dialog";
import { FieldError } from "@/ui/field";
import { useFocusKept } from "@/ui/hand-focus";
import { type Hint, KeyLine } from "@/ui/keys";
import { ResumeCard } from "@/ui/profile/resume-card";
import { useReading } from "@/ui/reading";
import { focusSettled, ResumeDesk, Settled } from "@/ui/resume/desk";
import { goTo, ResumeForm, unfolded } from "@/ui/resume/form";
import { PaperChoice, TEMPLATES, TemplateChoice } from "@/ui/resume/look-choice";
import { PreviewPane, usePreview } from "@/ui/resume/preview";
import { Mark } from "@/ui/status";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";
import { useAutosave } from "@/ui/use-autosave";
import { type Made, TailoredList } from "./tailored-list";

const HINTS: Hint[] = [
  ["enter", "next point"],
  ["backspace", "remove an empty point"],
  ["alt ↑", "move a point up"],
  ["alt ↓", "move it down"],
];

/** More to press on touch than there is to see. */
const ROOMY = "relative pointer-coarse:after:absolute pointer-coarse:after:-inset-3";

const begun = ({ document, unsure }: ResumeDraft): Editing => ({ document, unsure, open: [] });

/** The resume a person writes here. It stays a draft until they press the one button that puts it to use. */
export function ResumeBuilder({
  first,
  inUse: firstInUse,
  countries,
  tailored: firstTailored,
}: {
  first: ResumeDraft;
  inUse: Profile["resume"];
  countries: Country[];
  /** Their resumes for one job. */
  tailored: Made[];
}) {
  const { tellOthers, tellOnLeaving } = useReading();
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const [editing, setEditing] = useState(() => begun(first));
  const [look, setLook] = useState(first.look);
  const [inUse, setInUse] = useState(firstInUse);
  const [tailored, setTailored] = useState(firstTailored);
  /** Counts the times the PDF was read again: what was removed before cannot be put back into it. */
  const [reading, setReading] = useState(0);
  const [asking, setAsking] = useState<"use" | "read" | "changed" | null>(null);
  const [trouble, setTrouble] = useState<string | null>(null);
  /** The draft that went into use while this page was open. For an earlier one, see `wasUsed`. */
  const [used, setUsed] = useState<string | null>(null);
  const [firstDrawn] = useState(() => JSON.stringify([tidied(begun(first)).document, first.look]));

  const { document, unsure } = tidied(editing);
  const draft = { document, look, unsure };
  const says = JSON.stringify(draft);
  const [firstSays] = useState(says);
  useEffect(() => {
    if (says !== firstSays) tellOnLeaving();
  }, [says, firstSays, tellOnLeaving]);
  /** The saved draft that this one takes the place of. When there is another by then, the person decides. */
  const replaces = useRef(first.updatedAt);
  const save = async () => {
    const answer = await saveResume({ ...draft, replaces: replaces.current });
    if (answer.ok) replaces.current = answer.value;
    else if (answer.code === "draft_changed") setAsking("changed");
    return answer;
  };
  const saving = useAutosave(says, save);
  useFocusKept(() => window.document.querySelector("main h2[tabindex]"));
  const preview = usePreview(document, look);
  // Nothing written since it went into use, and the same PDF comes out of it. One uploaded later has another size.
  const wasUsed =
    !!inUse && !!first.updatedAt && inUse.uploadedAt >= first.updatedAt && preview.pdf?.length === inUse.bytes;
  const drawn = JSON.stringify([document, look]);
  const isUsed = used === drawn || (wasUsed && preview.current && drawn === firstDrawn);

  const jump = (path: string) => {
    setEditing((had) => unfolded(had, path));
    requestAnimationFrame(() => goTo(path));
  };
  // In what is on the page, where an entry that says nothing yet still has its place.
  const toFirstGuess = () => editing.unsure[0] && jump(editing.unsure[0]);
  const ask = (what: "use" | "read") => {
    setTrouble(null);
    setAsking(what);
  };
  // A question that makes way for another one closes after that one has opened, and must not take it along.
  const closed = (what: "use" | "read" | "changed") => setAsking((had) => (had === what ? null : had));
  const use = async () => {
    const answer = await run(async () => {
      await saving.flush();
      // Also when nothing was changed: a draft read from their PDF is not saved until now.
      const saved = await save();
      return saved.ok ? sendWithApplications({ updatedAt: saved.value }) : saved;
    });
    if (!answer.ok) return answer.code === "draft_changed" ? setAsking("changed") : setTrouble(answer.message);
    flushSync(() => {
      setInUse(answer.value);
      setUsed(drawn);
      setAsking(null);
    });
    focusSettled();
    say("This resume goes with your applications from now on.");
    tellOthers();
  };
  const readAgain = async () => {
    const answer = await run(() => readResumeAgain());
    if (!answer.ok) return setTrouble(answer.message);
    setEditing(begun(answer.value));
    setReading((had) => had + 1);
    setAsking(null);
    say("Read again. What it guessed is marked.");
  };

  /** The person chose between what is here and what was saved somewhere else meanwhile. */
  const keepThis = async () => {
    const answer = await run(() => saveResume(draft));
    if (!answer.ok) return setTrouble(answer.message);
    replaces.current = answer.value;
    setAsking(null);
    await saving.flush();
  };

  const uploaded = async () => {
    if (first.updatedAt || says !== firstSays) {
      await saving.flush();
      return say("This PDF goes with your applications now. What you wrote here is still here.");
    }
    const answer = await run(() => startFromUpload(replaces.current));
    if (!answer.ok) say(answer.message, { bad: true });
  };

  const count = editing.unsure.length;
  const saved = saving.why ? "Not saved" : saving.state || (first.updatedAt ? "Saved" : "Nothing saved yet");
  const action = isUsed ? (
    <Settled>In use</Settled>
  ) : (
    // Before anything is written, the PDF they may have is what to start with.
    <Button
      look={inUse || first.updatedAt || says !== firstSays ? "main" : "plain"}
      onClick={() => ask("use")}
      className="max-[22.5rem]:px-3"
    >
      Use this resume
    </Button>
  );
  return (
    <>
      <ResumeDesk
        title="Resume"
        state={
          <p className="text-muted" aria-live="polite">
            {saved}
          </p>
        }
        trouble={saving.why && `Not saved. ${saving.why}`}
        about={
          <div className="-mt-1 mb-5 grid gap-2 [overflow-wrap:anywhere]">
            <p className="text-pretty">
              {inUse ? (
                <>
                  <a href="/profile/resume.pdf" target="_blank" rel="noopener" className="link">
                    {inUse.fileName}
                  </a>{" "}
                  goes with your applications now.
                  {!isUsed && " What you write here is a draft until you press Use this resume."}{" "}
                  <button type="button" onClick={() => ask("read")} className={cx("link", ROOMY)}>
                    Read my PDF again
                  </button>
                </>
              ) : (
                "Write it here, or start from a PDF you have. It goes with your applications once you say so."
              )}
            </p>
            {tailored.map(
              (made) =>
                made.state === "proposed" && (
                  <p key={made.listingId} className="flex gap-2.5">
                    <Mark tone="waiting" />
                    <span>
                      Your AI made a resume for {made.jobTitle ?? "a job"}
                      {made.company && ` at ${made.company}`}.{" "}
                      <Link
                        href={`/resume/for/${encodeURIComponent(made.listingId)}`}
                        className={cx("link inline-block leading-tight", ROOMY)}
                      >
                        Read what it changed
                      </Link>
                    </span>
                  </p>
                ),
            )}
            {!inUse && <ResumeCard resume={null} onUploaded={uploaded} />}
          </div>
        }
        action={action}
        preview={(show) => (
          <PreviewPane
            preview={preview}
            document={editing.document}
            action={action}
            onPlace={(path) => {
              show();
              jump(path);
            }}
            templates={<TemplateChoice look={look} onLook={setLook} />}
            paper={<PaperChoice look={look} onLook={setLook} />}
          />
        )}
      >
        <div>
          {count > 0 && (
            <div
              // It lies on the rule of the part under it.
              className="wait relative z-10 -mx-4 -mb-px flex min-h-11 flex-wrap items-center gap-x-2.5 px-4 max-[33rem]:pt-2 lg:max-xl:gap-x-2 lg:max-xl:text-sm lg:sticky lg:top-0 lg:-mr-8 lg:-ml-5 lg:pl-5"
            >
              <Mark tone="waiting" />
              <p className="mr-auto py-1 leading-snug">
                <b>{plural(count, "guess", "guesses")}</b> <span className="lg:max-[84rem]:sr-only">from your PDF</span>{" "}
                to check
              </p>
              <div className="-mr-1.5 flex gap-x-1 max-sm:ml-6.5">
                <Button look="quiet" onClick={toFirstGuess}>
                  {count < first.unsure.length ? "Next" : "Show me"}
                </Button>
                <Button look="quiet" onClick={() => setEditing((had) => ({ ...had, unsure: [] }))}>
                  All are right
                </Button>
              </div>
            </div>
          )}
          <ResumeForm key={reading} editing={editing} onEdit={setEditing} countries={countries} />
        </div>
        <TailoredList
          tailored={tailored}
          onDeleted={(gone) => {
            setTailored((had) => had.filter((one) => one !== gone));
            tellOthers();
          }}
        />
      </ResumeDesk>
      <Dialog
        open={asking === "use"}
        onClose={() => closed("use")}
        title="Use this resume?"
        actions={
          <>
            <Button look="main" onClick={use} busy={busy} disabled={!preview.current || preview.trouble !== null}>
              Use this resume
            </Button>
            <Button look="quiet" onClick={() => setAsking(null)} disabled={busy}>
              Not yet
            </Button>
          </>
        }
      >
        <p>
          {fileNameFor(document)}, in the {TEMPLATES.find(({ template }) => template === look.template)?.name} template,
          goes with every application you start from now on
          {inUse ? `, in place of ${inUse.fileName === fileNameFor(document) ? "the one before" : inUse.fileName}` : ""}
          . Applications that are already prepared keep the resume they have.
        </p>
        {inUse && <p className="mt-2 text-muted">AIHawk keeps one resume. To go back to the other, upload it again.</p>}
        {unsure.length > 0 && (
          <p className="mt-2 flex gap-2.5">
            <Mark tone="waiting" />
            {plural(unsure.length, "place")} {unsure.length === 1 ? "is" : "are"} still marked for you to check.
          </p>
        )}
        <div role="alert">
          {(trouble || preview.trouble) && <FieldError>{trouble ?? preview.trouble?.message}</FieldError>}
        </div>
      </Dialog>
      <Dialog
        open={asking === "read"}
        onClose={() => closed("read")}
        title="Read your PDF again?"
        actions={
          <>
            <Button look="main" onClick={readAgain} busy={busy}>
              Read it again
            </Button>
            <Button look="quiet" onClick={() => setAsking(null)} disabled={busy}>
              Keep what is here
            </Button>
          </>
        }
      >
        <p>What {inUse?.fileName} says takes the place of everything written here.</p>
        <div role="alert">{trouble && <FieldError>{trouble}</FieldError>}</div>
      </Dialog>
      <Dialog
        open={asking === "changed"}
        onClose={() => closed("changed")}
        title="Which one do you want to keep?"
        actions={
          <>
            <Button look="main" onClick={() => router.refresh()} disabled={busy}>
              Open the newer one
            </Button>
            <Button onClick={keepThis} busy={busy}>
              Keep this one
            </Button>
          </>
        }
      >
        <p>
          Your resume was changed in another tab or app since you opened it here. Only one of the two can stay, and what
          you wrote on this page is not saved yet.
        </p>
        <div role="alert">{trouble && <FieldError>{trouble}</FieldError>}</div>
      </Dialog>
      <KeyLine hints={HINTS} />
    </>
  );
}
