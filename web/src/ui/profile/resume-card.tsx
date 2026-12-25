"use client";

import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { type DragEvent, useRef, useState } from "react";
import { MAX_RESUME_BYTES, type Profile } from "@/contract/schema";
import { deleteResume, uploadResume } from "@/site/actions/profile";
import { fileSize } from "@/site/words";
import { Button, ButtonLink, buttonClass } from "../button";
import { cx } from "../cx";
import { Dialog } from "../dialog";
import { FieldError } from "../field";
import { handFocus } from "../hand-focus";
import { Mark } from "../status";
import { useSay } from "../toast";
import { useAct } from "../use-act";
import { When } from "../when";

/** The resume that goes with applications: dropped here, read again, replaced or taken away. */
export function ResumeCard({
  resume,
  onUploaded,
}: {
  resume: Profile["resume"];
  onUploaded?: () => void | Promise<void>;
}) {
  const router = useRouter();
  const building = usePathname() === "/resume";
  const say = useSay();
  const { busy, run } = useAct();
  const picker = useRef<HTMLInputElement>(null);
  const [over, setOver] = useState(false);
  const [trouble, setTrouble] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);

  const take = async (file: File | undefined) => {
    if (!file || busy) return;
    // The server checks both again. Here it saves an upload that cannot work.
    if (!/\.pdf$/i.test(file.name))
      return setTrouble("This file is not a PDF. Save your resume as a PDF and try again.");
    if (file.size > MAX_RESUME_BYTES) return setTrouble("This file is over 4 MB. Save a smaller PDF and try again.");
    setTrouble(null);
    const form = new FormData();
    form.set("resume", file);
    const answer = await run(() => uploadResume(form));
    if (picker.current) picker.current.value = "";
    if (!answer.ok) return setTrouble(answer.message);
    say(resume ? "Resume replaced." : "Resume read. What it says is filled in for you.");
    await onUploaded?.();
    router.refresh();
  };
  const remove = async () => {
    const answer = await run(() => deleteResume());
    if (!answer.ok) {
      setAsking(false);
      return setTrouble(answer.message);
    }
    handFocus(() => setAsking(false), "main h1");
    router.refresh();
  };
  const dropped = (event: DragEvent) => {
    event.preventDefault();
    setOver(false);
    take(event.dataTransfer.files[0]);
  };

  const drop = {
    onDragOver: (event: DragEvent) => {
      event.preventDefault();
      setOver(true);
    },
    onDragLeave: () => setOver(false),
    onDrop: dropped,
  };
  const wrong = trouble && (
    <div role="alert" className="mt-4 flex items-center gap-2 text-bad">
      <Mark tone="failed" />
      <FieldError>{trouble}</FieldError>
    </div>
  );
  return (
    <>
      <input
        ref={picker}
        type="file"
        accept="application/pdf,.pdf"
        aria-label="Your resume, as a PDF"
        className="sr-only"
        tabIndex={-1}
        onChange={(event) => take(event.target.files?.[0])}
      />
      {resume ? (
        <div {...drop} className={cx("rounded", over && "bg-hover outline-8 outline-hover")}>
          <div className="flex flex-wrap items-center justify-between gap-x-8 gap-y-3">
            <div className="min-w-0">
              <p className="text-lg leading-snug [overflow-wrap:anywhere]">{resume.fileName}</p>
              <p className="text-muted">
                {fileSize(resume.bytes)}, uploaded <When at={resume.uploadedAt} ago />
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2 max-sm:-ml-1.5">
              <a href="/profile/resume.pdf" target="_blank" rel="noopener" className={buttonClass({ look: "quiet" })}>
                Open
              </a>
              <ButtonLink href="/resume" look="quiet">
                Edit
              </ButtonLink>
              <Button look="quiet" onClick={() => setAsking(true)} disabled={busy}>
                Delete
              </Button>
              <Button onClick={() => picker.current?.click()} busy={busy}>
                {busy ? "Reading it" : "Replace"}
              </Button>
            </div>
          </div>
          {wrong}
        </div>
      ) : (
        // biome-ignore lint/a11y/noStaticElementInteractions: the button in it does the same for the keyboard
        // biome-ignore lint/a11y/useKeyWithClickEvents: the button in it does the same for the keyboard
        <div
          {...drop}
          onClick={(event) => !(event.target as Element).closest("a, button") && picker.current?.click()}
          className={cx(
            "grid cursor-pointer content-center rounded border border-edge border-dashed px-6 py-6 sm:px-9",
            !building && "min-h-52",
            over && "border-ink bg-hover",
          )}
        >
          <p className="display text-d3">
            {busy ? (
              "Reading your resume"
            ) : over ? (
              "Let go"
            ) : (
              <>
                <span className="pointer-coarse:hidden">Drop your resume here</span>
                <span className="hidden pointer-coarse:inline">Add your resume</span>
              </>
            )}
          </p>
          <p className="mt-2">A PDF of up to 4 MB. Your details are read from it.</p>
          <div className="mt-4 flex flex-wrap items-center gap-x-5 gap-y-3">
            <Button look="main" onClick={() => picker.current?.click()} busy={busy}>
              Choose a file
            </Button>
            {!building && (
              <p>
                No PDF?{" "}
                <Link href="/resume" className="link">
                  Write your resume here
                </Link>
              </p>
            )}
          </div>
          {wrong}
        </div>
      )}
      <Dialog
        open={asking}
        onClose={() => setAsking(false)}
        title="Delete your resume?"
        actions={
          <>
            <Button look="danger" onClick={remove} busy={busy}>
              Delete it
            </Button>
            <Button look="quiet" onClick={() => setAsking(false)}>
              Keep it
            </Button>
          </>
        }
      >
        <p>
          AIHawk cannot apply for you until you upload another. Versions made from it are deleted too. What companies
          already received stays with them.
        </p>
      </Dialog>
    </>
  );
}
