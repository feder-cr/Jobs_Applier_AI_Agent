import { Page, Top } from "@/ui/heading";
import { Shape } from "../shape";

const APPS = ["claude", "claude-code", "chatgpt", "codex", "cursor", "terminal", "other"];

export default function Loading() {
  return (
    <Page>
      <Top title="Connect the app you have open">
        <p className="min-w-0 flex-1 basis-96 text-pretty text-muted leading-snug">
          It runs on the plan you already pay for. The first time, it opens this site and asks you to sign in with your
          email.
        </p>
      </Top>
      {APPS.map((app) => (
        <div key={app} className="flex h-15.25 items-center border-rule border-t">
          <Shape className="h-6 w-72" />
        </div>
      ))}
    </Page>
  );
}
