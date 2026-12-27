import type { Metadata } from "next";
import { isDark } from "@/site/look";
import { person } from "@/site/session";
import { Alone } from "@/ui/alone";
import { ButtonLink } from "@/ui/button";
import { Message } from "@/ui/message";
import { Shell } from "@/ui/shell";
import { Toasts } from "@/ui/toast";

export const metadata: Metadata = { title: "Not found" };

const TITLE = "There is no page here";
const WHY = <p>The address may be mistyped, or what was here is gone.</p>;

/** Someone who is signed in keeps every place beside them, also here. */
export default async function NotFound() {
  // When the server behind the pages does not answer, it is still true that there is no page here.
  const me = await person().catch(() => null);
  if (!me) {
    return (
      <Alone title={TITLE} intro={WHY}>
        <ButtonLink look="main" size="lg" href="/">
          Start page
        </ButtonLink>
      </Alone>
    );
  }
  return (
    // Next draws this along with every page of the site, so it asks for no numbers: the side goes without them.
    <Toasts>
      <Shell packs="Packs" waiting={0} startsDark={await isDark()}>
        <Message
          title={TITLE}
          action={
            <ButtonLink look="main" href="/jobs">
              Find jobs
            </ButtonLink>
          }
        >
          {WHY}
        </Message>
      </Shell>
    </Toasts>
  );
}
