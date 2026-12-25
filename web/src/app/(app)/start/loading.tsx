import { Page, Top } from "@/ui/heading";
import { Shape } from "../shape";

export default function Loading() {
  return (
    <Page>
      <Top title="Set this up once" />
      <span role="status" className="sr-only">
        Looking how far you are
      </span>
      {["resume", "details"].map((step) => (
        <div key={step} className="flex h-15.25 items-center gap-4 border-rule border-t">
          <Shape className="size-7" />
          <Shape className="h-6 w-56" />
        </div>
      ))}
    </Page>
  );
}
