import type { Metadata } from "next";
import Link from "next/link";
import { requirePerson } from "@/site/session";
import { Page, Part, Top } from "@/ui/heading";
import { DeleteData } from "./delete-data";
import { Devices } from "./devices";
import { SignOut } from "./sign-out";

export const metadata: Metadata = { title: "Account" };

export default async function AccountPage() {
  const me = await requirePerson();
  const keys = await me.keys();
  // A long address breaks at the @ before it breaks inside a word.
  const at = me.email.indexOf("@");
  return (
    <Page>
      <Top title="Account">
        <p className="min-w-0 [overflow-wrap:anywhere]">
          You are signed in as{" "}
          <b>
            {me.email.slice(0, at)}
            <wbr />
            {me.email.slice(at)}
          </b>
        </p>
        <SignOut />
      </Top>
      <Part
        id="devices"
        title="Signed in as you"
        hint="Everything that can use AIHawk as you. Sign out what you do not know."
      >
        <Devices keys={keys} />
      </Part>
      <Part id="data" title="Your data">
        <p className="max-w-[68ch]">
          AIHawk keeps your <To href="/resume">resume</To>, your <To href="/profile">details</To>, your{" "}
          <To href="/inbox">inbox</To> and your <To href="/applications">applications</To>. The{" "}
          <To href="/privacy">privacy policy</To> says why, and who gets what.
        </p>
        <DeleteData />
      </Part>
    </Page>
  );
}

const To = ({ href, children }: { href: string; children: string }) => (
  <Link href={href} className="link">
    {children}
  </Link>
);
