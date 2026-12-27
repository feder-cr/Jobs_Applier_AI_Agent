import { ButtonLink } from "@/ui/button";
import { Page, Top } from "@/ui/heading";

export default function NotFound() {
  return (
    <Page>
      <Top title="There is nothing here" />
      <p className="mb-5 max-w-[60ch]">
        What was at this address is gone, or it belongs to another account than the one you are signed in to.
      </p>
      <ButtonLink look="main" href="/applications">
        Your applications
      </ButtonLink>
    </Page>
  );
}
