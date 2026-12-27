"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import type { AiStatus } from "@/contract/schema";
import { forgetComputer } from "@/site/actions/ai";
import { PLAN_NAMES } from "@/site/ai-work";
import { Button } from "@/ui/button";
import { Dialog } from "@/ui/dialog";
import { handFocus } from "@/ui/hand-focus";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";
import { When } from "@/ui/when";
import { Row } from "./row";

type Computer = AiStatus["computers"][number];

const states = (plan: string) => ({
  ready: `On, and using your ${plan} plan`,
  signed_out: `On, but signed out of ${plan}. Sign in there.`,
  limit: `On. Your ${plan} plan is at its limit for now.`,
});

const away = (plan: string) => `Not connected. To connect it again, press Connect ${plan} below on that computer.`;

/** A line of the list for each computer. */
export function Computers({
  computers,
  offered,
  works,
}: {
  computers: Computer[];
  offered: AiStatus["offered"];
  works?: string;
}) {
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const [asking, setAsking] = useState<Computer | null>(null);
  const forget = async () => {
    if (!asking) return;
    const answer = await run(() => forgetComputer({ computerId: asking.computerId }));
    // On to where another one is linked.
    if (answer.ok) handFocus(() => setAsking(null), `#${asking.plan} button`);
    else setAsking(null);
    say(answer.ok ? `${asking.name} is forgotten.` : answer.message, { bad: !answer.ok });
    router.refresh();
  };
  return (
    <>
      {computers.map((computer) => {
        const { computerId, name, online, lastSeenAt, plan, state } = computer;
        const takes = offered[plan];
        const tone = online && takes ? (state === "ready" ? "done" : "waiting") : "unsure";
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
            {!takes
              ? `Gets no work: this website does not take work from a ${PLAN_NAMES[plan]} plan now.`
              : online
                ? states(PLAN_NAMES[plan])[state]
                : away(PLAN_NAMES[plan])}
            {takes && !online && lastSeenAt && (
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
        <p>
          {asking?.name} gets no more work from AIHawk. To use it again, press Connect{" "}
          {asking ? PLAN_NAMES[asking.plan] : ""} on this page from that computer.
        </p>
      </Dialog>
    </>
  );
}
