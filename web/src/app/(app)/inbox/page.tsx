import type { Metadata } from "next";
import Link from "next/link";
import { type ReactNode, Suspense } from "react";
import type { PersonApi } from "@/contract/api";
import type { Message } from "@/contract/schema";
import { attempt } from "@/site/answer";
import { requirePerson } from "@/site/session";
import { ButtonLink } from "@/ui/button";
import { CopyButton } from "@/ui/copy";
import { cx } from "@/ui/cx";
import { Trouble, Waiting } from "@/ui/empty";
import { Page, Top } from "@/ui/heading";
import { withLinks } from "@/ui/prose";
import { Mark } from "@/ui/status";
import { At, When } from "@/ui/when";
import { LIST, SIDES } from "../applications/frame";
import { Shape } from "../shape";
import { asksSomething } from "./asks";
import { MailKeys } from "./mail-keys";

export const metadata: Metadata = { title: "Inbox" };

const one = (value: string | string[] | undefined) => (typeof value === "string" ? value : undefined);
const address = (messageId?: string, cursor?: string) =>
  `/inbox?${new URLSearchParams({ ...(messageId && { message: messageId }), ...(cursor && { cursor }) })}`;

/**
 * The mail companies sent to the person's AIHawk address. A wide screen has the list beside a mail, the newest unless
 * they picked one. A phone has one or the other.
 */
export default async function InboxPage({ searchParams }: PageProps<"/inbox">) {
  const me = await requirePerson();
  const params = await searchParams;
  const [picked, cursor] = [one(params.message), one(params.cursor)];
  const [page, profile] = await Promise.all([attempt(() => me.inbox({ cursor, limit: 30 })), me.profile()]);
  if (!page.ok) {
    return (
      <Page>
        <Trouble message={page.message} />
      </Page>
    );
  }
  const { messages, nextCursor } = page.value;
  const mine = profile.mail.address;
  if (messages.length === 0) return <NoMail mine={mine} email={me.email} />;
  const open = picked ?? messages[0]?.messageId;
  return (
    <main id="main" className="lg:flex lg:h-dvh lg:flex-col">
      {/* A phone shows the mail alone, and still says which page this is. */}
      {picked && <h1 className="sr-only lg:hidden">Inbox</h1>}
      <div className={cx("border-rule border-b px-4 lg:px-5", picked && "max-lg:hidden")}>
        <Top title="Inbox">
          {mine && (
            <p className="min-w-0 [overflow-wrap:anywhere]">
              <span className="max-sm:sr-only">Companies write to</span> <b className="mr-2">{mine}</b>{" "}
              <CopyButton text={mine} />
            </p>
          )}
        </Top>
      </div>
      <div className="lg:flex lg:min-h-0 lg:flex-1">
        <section
          aria-label="Messages"
          className={cx(
            LIST,
            "[scrollbar-width:thin] lg:overflow-y-auto lg:overscroll-contain",
            picked && "max-lg:hidden",
          )}
        >
          <ul>
            {messages.map((message) => (
              <Row key={message.messageId} message={message} open={message.messageId === open} cursor={cursor} />
            ))}
          </ul>
          {(cursor || nextCursor) && (
            <nav aria-label="Pages" className="flex justify-between px-4 py-4 lg:px-5">
              {cursor ? <ButtonLink href="/inbox">Newest</ButtonLink> : <span />}
              {nextCursor && <ButtonLink href={address(undefined, nextCursor)}>Older</ButtonLink>}
            </nav>
          )}
        </section>
        <section
          key={open}
          aria-label="Message"
          className={cx(
            "[scrollbar-width:thin] lg:min-w-0 lg:flex-1 lg:overflow-y-auto lg:overscroll-contain",
            !picked && "max-lg:hidden",
          )}
        >
          {open && (
            <Suspense key={open} fallback={<Opening />}>
              <Letter me={me} messageId={open} back={address(undefined, cursor)} />
            </Suspense>
          )}
        </section>
      </div>
      <MailKeys open={open} />
    </main>
  );
}

function Row({ message, open, cursor }: { message: Message; open: boolean; cursor?: string }) {
  const asks = asksSomething(message);
  return (
    <li className="border-rule border-b">
      <div
        className={cx(
          "relative grid h-15.75 grid-cols-[minmax(0,1fr)] content-center px-4 lg:px-5",
          open ? "lg:bg-open" : "hover:bg-hover",
        )}
      >
        <p className="flex items-center justify-between gap-4">
          <span className="truncate text-[1.0625rem]">{message.fromName ?? message.from}</span>
          <When at={message.receivedAt} className="nums shrink-0 text-muted text-sm" />
        </p>
        <p className="flex items-center justify-between gap-4">
          <span className="truncate text-muted">
            <Link
              href={address(message.messageId, cursor)}
              scroll={false}
              data-mail={message.messageId}
              aria-current={open ? "true" : undefined}
              className="text-ink after:absolute after:inset-0 focus-visible:outline-none focus-visible:after:outline-2 focus-visible:after:outline-wait focus-visible:after:-outline-offset-2"
            >
              {asks && <span className="sr-only">Seems to wait for you: </span>}
              {message.subject ?? "No subject"}
            </Link>
            <span className="ml-2">{message.preview}</span>
          </span>
          {/* The eye for what waits, a tick for a code, which AIHawk reads by itself. */}
          {asks && <Mark tone="waiting" />}
          {message.isCode && (
            <span className="flex shrink-0 items-center gap-2 text-good">
              <Mark tone="done" /> Code
            </span>
          )}
        </p>
      </div>
    </li>
  );
}

function Opening() {
  return (
    <div className={cx(SIDES, "pt-6")}>
      <Shape className="mb-3 h-9 w-72" />
      <Waiting rows={3} words label="Opening the message" />
    </div>
  );
}

async function Letter({ me, messageId, back }: { me: PersonApi; messageId: string; back: string }) {
  const read = await attempt(() => me.message(messageId));
  const top = (
    <Link href={back} className="link mb-2 inline-block pointer-coarse:min-w-11 pointer-coarse:py-2.5 lg:hidden">
      Inbox
    </Link>
  );
  if (!read.ok) {
    return (
      <div className={cx(SIDES, "py-3 lg:py-6")}>
        {top}
        <Trouble message={read.message} />
      </div>
    );
  }
  const { subject, from, fromName, to, receivedAt, isCode, text } = read.value;
  const title = subject ?? "No subject";
  return (
    <article className={cx(SIDES, "pt-3 pb-12 lg:pt-6")}>
      {top}
      <h2 className={cx("display [overflow-wrap:anywhere]", title.length > 48 ? "text-d4" : "text-d2")}>{title}</h2>
      <dl className="mt-3 mb-5 grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-0.5 border-rule border-b pb-4 text-muted [overflow-wrap:anywhere]">
        <Line name="From">
          {fromName && <b className="text-ink">{fromName} </b>}
          {from}
        </Line>
        <Line name="To">{to}</Line>
        <Line name="When">
          <At at={receivedAt} />
        </Line>
      </dl>
      {asksSomething(read.value) && (
        <p className="wait mb-5 flex max-w-[66ch] items-center gap-3 rounded px-4 py-3">
          <Mark tone="waiting" className="size-7" />
          <span className="min-w-0 [overflow-wrap:anywhere]">
            It looks like {fromName ?? "the company"} waits for you.
          </span>
        </p>
      )}
      {isCode && (
        <p className="mb-5 flex max-w-[66ch] gap-3 text-muted">
          <Mark tone="done" />
          <span>
            AIHawk reads codes like this one by itself when an application waits for them. You only need it if you asked
            for it.
          </span>
        </p>
      )}
      <p className="max-w-[66ch] whitespace-pre-line text-[1.0625rem] leading-relaxed [overflow-wrap:anywhere]">
        {withLinks(text)}
      </p>
    </article>
  );
}

function Line({ name, children }: { name: string; children: ReactNode }) {
  return (
    <>
      <dt>{name}</dt>
      <dd>{children}</dd>
    </>
  );
}

/** `mine` is the address companies write to, once there is one. `email` is the person's own. */
function NoMail({ mine, email }: { mine: string | null; email: string }) {
  return (
    <Page>
      <Top title="No mail yet" />
      <div className="grid max-w-[60ch] justify-items-start gap-4 [overflow-wrap:anywhere]">
        {mine ? (
          <p>
            Companies write to <b className="mr-2">{mine}</b> <CopyButton text={mine} />
          </p>
        ) : (
          <p>AIHawk makes an address for you with your first application. That is where companies write to you.</p>
        )}
        <p>
          When one does, you read it here, and AIHawk emails you at <b>{email}</b>.
        </p>
        {!mine && (
          <ButtonLink look="main" href="/jobs">
            Find jobs
          </ButtonLink>
        )}
      </div>
    </Page>
  );
}
