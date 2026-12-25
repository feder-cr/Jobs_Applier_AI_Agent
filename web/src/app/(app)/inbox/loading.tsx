import { cx } from "@/ui/cx";
import { Waiting } from "@/ui/empty";
import { Top } from "@/ui/heading";
import { LIST } from "../applications/frame";

export default function Loading() {
  return (
    <main id="main" className="lg:flex lg:h-dvh lg:flex-col">
      <div className="border-rule border-b px-4 lg:px-5">
        <Top title="Inbox" />
      </div>
      <div className={cx(LIST, "px-4 lg:min-h-0 lg:flex-1 lg:px-5")}>
        <Waiting rows={7} label="Reading your mail" />
      </div>
    </main>
  );
}
