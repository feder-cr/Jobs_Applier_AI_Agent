import { ButtonLink } from "@/ui/button";
import { cx } from "@/ui/cx";
import { SIDES } from "./frame";
import { Head, Pane } from "./pane";

export default function NotFound() {
  return (
    <Pane label="Application">
      <Head title="There is nothing here" />
      <div className={cx(SIDES, "pb-10")}>
        <p className="mb-5 max-w-[60ch]">
          What was at this address is gone, or it belongs to another account than the one you are signed in to.
        </p>
        <ButtonLink look="main" href="/applications">
          Your applications
        </ButtonLink>
      </div>
    </Pane>
  );
}
