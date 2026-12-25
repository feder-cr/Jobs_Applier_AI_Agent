"use client";

import { useRouter } from "next/navigation";
import { type FormEvent, useState } from "react";
import { deleteData } from "@/site/actions/account";
import { DELETE_WORDS } from "@/site/config";
import { Button } from "@/ui/button";
import { Dialog } from "@/ui/dialog";
import { Field, FieldError, TextInput } from "@/ui/field";
import { Mark } from "@/ui/status";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";

export function DeleteData() {
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const [open, setOpen] = useState(false);
  const [typed, setTyped] = useState("");
  const [trouble, setTrouble] = useState<string | null>(null);
  const [goesOn, setGoesOn] = useState(false);
  const agreed = typed.trim().toLowerCase() === DELETE_WORDS;
  const erase = async (event: FormEvent) => {
    event.preventDefault();
    if (!agreed) return;
    const answer = await run(() => deleteData({ typed }));
    if (!answer.ok) return setTrouble(answer.message);
    setOpen(false);
    setTyped("");
    setGoesOn(!answer.value.done);
    if (answer.value.done) say("Your data is deleted.");
    router.refresh();
  };
  return (
    <>
      <p className="mt-2 max-w-[68ch]">
        Deleting erases all of it. Your account stays, with the applications you bought. Companies keep what they
        already received.
      </p>
      <div role="status">
        {goesOn && (
          <p className="mt-4 flex max-w-[60ch] gap-3">
            <Mark tone="working" className="mt-px" />
            <span>
              What was here is deleted. The rest is deleted as soon as nothing of yours is being sent any more. That
              happens by itself, so there is nothing left for you to do.
            </span>
          </p>
        )}
      </div>
      <Button look="danger" onClick={() => setOpen(true)} className="mt-4">
        Delete my data
      </Button>
      <Dialog
        open={open}
        onClose={() => setOpen(false)}
        title="Delete everything about you?"
        actions={
          <>
            <Button look="danger" type="submit" form="delete-data" disabled={!agreed} busy={busy}>
              Delete my data
            </Button>
            <Button look="quiet" onClick={() => setOpen(false)}>
              Keep it
            </Button>
          </>
        }
      >
        <form id="delete-data" onSubmit={erase}>
          <p>
            This cannot be undone. Applications that have not been sent yet are stopped, and stay used. One that is
            being sent right now may still reach the company. Your AIHawk address goes too, so companies can no longer
            write to you there.
          </p>
          <Field label={`Type "${DELETE_WORDS}" to go on`} className="mt-5">
            {(control) => (
              <TextInput
                {...control}
                value={typed}
                autoComplete="off"
                autoCapitalize="none"
                onChange={(event) => setTyped(event.target.value)}
              />
            )}
          </Field>
          {trouble && (
            <div role="alert">
              <FieldError>{trouble}</FieldError>
            </div>
          )}
        </form>
      </Dialog>
    </>
  );
}
