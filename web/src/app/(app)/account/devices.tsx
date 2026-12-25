"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import type { DeviceKey } from "@/contract/schema";
import { revokeKey } from "@/site/actions/account";
import { Button } from "@/ui/button";
import { Dialog } from "@/ui/dialog";
import { handFocus } from "@/ui/hand-focus";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";
import { When } from "@/ui/when";

export function Devices({ keys }: { keys: DeviceKey[] }) {
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const [asking, setAsking] = useState<DeviceKey | null>(null);
  const sorted = keys.toSorted((a, b) => Number(b.current) - Number(a.current));
  const revoke = async () => {
    if (!asking) return;
    const answer = await run(() => revokeKey({ keyId: asking.keyId }));
    if (answer.ok) handFocus(() => setAsking(null), "#devices h2");
    else setAsking(null);
    say(answer.ok ? `${asking.device} is signed out.` : answer.message, { bad: !answer.ok });
    router.refresh();
  };
  return (
    <>
      <ul className="-my-3 divide-y divide-rule">
        {sorted.map((key) => (
          <li key={key.keyId} className="flex items-center justify-between gap-5 py-3">
            <div className="min-w-0">
              <p className="leading-snug [overflow-wrap:anywhere]">{key.device}</p>
              <p className="text-muted text-sm">
                {key.lastUsedAt ? (
                  <>
                    Used <When at={key.lastUsedAt} ago />
                  </>
                ) : (
                  "Not used yet"
                )}
                , added <When at={key.createdAt} ago />
              </p>
            </div>
            {key.current ? (
              <span className="shrink-0 text-muted">This browser</span>
            ) : (
              <Button size="sm" onClick={() => setAsking(key)} aria-label={`Sign out ${key.device}`}>
                Sign out
              </Button>
            )}
          </li>
        ))}
      </ul>
      <Dialog
        open={asking !== null}
        onClose={() => setAsking(null)}
        title="Sign it out?"
        actions={
          <>
            <Button look="danger" onClick={revoke} busy={busy}>
              Sign out
            </Button>
            <Button look="quiet" onClick={() => setAsking(null)}>
              Keep it
            </Button>
          </>
        }
      >
        <p>
          {asking?.device} stops working with AIHawk at once. Applications it started go on. To use it again, sign in
          there again.
        </p>
      </Dialog>
    </>
  );
}
