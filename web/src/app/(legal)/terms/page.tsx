import type { Metadata } from "next";
import Link from "next/link";
import { backend } from "@/site/backend";
import { dollars } from "@/site/words";
import { Paper, Says, Write } from "../paper";

export const metadata: Metadata = {
  title: "Terms",
  description: "What AIHawk does and does not promise, what it costs, and what goes out in your name.",
  alternates: { canonical: "/terms" },
};

const list = new Intl.ListFormat("en-GB", { type: "disjunction" });

export default async function TermsPage() {
  const { freeApplications, priceCents, packs } = await (await backend()).offer();
  return (
    <Paper title="Terms" date="2026-12-24">
      <Says title="Who runs this">
        <p>
          AIHawk is an open source project, started by Federico Elia. This website is run by Tsenta, Inc., and these
          terms are between you and that company. For questions, write to <Write />.
        </p>
      </Says>
      <Says title="What AIHawk does">
        <p>
          It finds jobs, fills in the companies’ forms with your resume and your details, and sends them when you say
          so.
        </p>
        <p>
          It does not promise you an interview or a job, that a posting is still open, or that a company reads what you
          send. It comes as it is, and may be out of reach at times.
        </p>
      </Says>
      <Says title="What goes out in your name">
        <p>
          Apply for yourself only, and with what is true. You read each form before it goes, or you say yes to a list of
          jobs without reading. Either way, what goes out in your name is yours to check. So is what an AI proposes: it
          can be wrong.
        </p>
      </Says>
      <Says title="Your account">
        <p>
          It is for you alone. Give nobody the codes we email you, and sign out what you do not know, under{" "}
          <Link href="/account" className="link">
            Account
          </Link>
          .
        </p>
      </Says>
      <Says title="What it costs">
        <p>
          Looking is free. So are your first {freeApplications} applications, once for each person. Each one after that
          is {dollars(priceCents)}, in packs of{" "}
          {list.format(packs.map(({ applications }) => applications.toLocaleString("en-US")))}. The checkout shows what
          you pay, with any tax, before you pay it. Nothing renews by itself.
        </p>
        <p>An application that fails is not charged, and neither is one you decide not to send.</p>
      </Says>
      <Says title="Money back">
        <p>
          You can have back what you paid for applications you have not used. Write to <Write /> from the email you sign
          in with. Rights that the law gives you beyond this stay yours.
        </p>
      </Says>
      <Says title="Fair use">
        <p>
          Do not send companies what you do not mean, copy the list of jobs, try to break in, or take the free
          applications twice. AIHawk limits how much one person can ask for at once.
        </p>
      </Says>
      <Says title="When it ends">
        <p>
          You can stop whenever you like, and delete your data under Account. We can close an account that breaks these
          terms. AIHawk itself can end too. Then you get back what you paid for applications you have not used.
        </p>
      </Says>
      <Says title="Changes">
        <p>These terms can change. The date at the top says when they last did. What you bought before stays yours.</p>
      </Says>
    </Paper>
  );
}
