"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import type { AiStatus } from "@/contract/schema";
import { forgetComputer } from "@/site/actions/ai";
import { Button } from "@/ui/button";
import { Dialog } from "@/ui/dialog";
import { handFocus } from "@/ui/hand-focus";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";
import { When } from "@/ui/when";
import { Row } from "./row";

type Computer = AiStatus["computers"][number];

const STATE = {
  ready: "On, and signed in to ChatGPT",
  signed_out: "On, but signed out of ChatGPT. Sign in there.",
  limit: "On. Your ChatGPT plan is at its limit for now.",
};

const AWAY = "Not connected. Run aihawk link on it.";

/** A line of the list for each computer. */
export function Computers({ computers, offered, works }: { computers: Computer[]; offered: boolean; works?: string }) {
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const [asking, setAsking] = useState<Computer | null>(null);
  const forget = async () => {
    if (!asking) return;
    const answer = await run(() => forgetComputer({ computerId: asking.computerId }));
    // On to where another one is linked.
    if (answer.ok) handFocus(() => setAsking(null), "#chatgpt summary");
    else setAsking(null);
    say(answer.ok ? `${asking.name} is forgotten.` : answer.message, { bad: !answer.ok });
    router.refresh();
  };
  return (
    <>
      {computers.map((computer) => {
        const { computerId, name, online, lastSeenAt, chatgpt } = computer;
        const tone = online && offered ? (chatgpt === "ready" ? "done" : "waiting") : "unsure";
        return (
          <Row
            key={computerId}
            tone={tone}
            name={name}
            works={computerId === works}
            actions={
              <Button size="sm" onClick={() => setAsking(computer)} aria-label={`Forget ${name}`}>
                Forget
              </Button>
            }
          >
            {!offered ? "Gets no work: this website does not use computers now." : online ? STATE[chatgpt] : AWAY}
            {offered && !online && lastSeenAt && (
              <>
                {" "}
                Last seen <When at={lastSeenAt} ago />.
              </>
            )}
          </Row>
        );
      })}
      <Dialog
        open={asking !== null}
        onClose={() => setAsking(null)}
        title="Forget this computer?"
        actions={
          <>
            <Button look="danger" onClick={forget} busy={busy}>
              Forget it
            </Button>
            <Button look="quiet" onClick={() => setAsking(null)}>
              Keep it
            </Button>
          </>
        }
      >
        <p>{asking?.name} gets no more work from AIHawk. To use it again, run aihawk link there and type a new code.</p>
      </Dialog>
    </>
  );
}
