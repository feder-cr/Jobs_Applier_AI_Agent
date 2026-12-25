"use client";

import { signOut } from "@/site/actions/account";
import { Button } from "@/ui/button";
import { useAct } from "@/ui/use-act";

export function SignOut() {
  const { busy, run } = useAct();
  const leave = async () => {
    await run(() => signOut());
    // A whole new page, so that nothing of theirs stays in this tab's memory.
    window.location.assign("/");
  };
  return (
    <Button size="sm" onClick={leave} busy={busy} className="max-sm:mt-2">
      Sign out
    </Button>
  );
}
