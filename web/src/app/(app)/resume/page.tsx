import type { Metadata } from "next";
import { countries } from "@/site/countries";
import { requirePerson } from "@/site/session";
import { Reading } from "@/ui/reading";
import { ResumeBuilder } from "./builder";

export const metadata: Metadata = { title: "Resume" };

export default async function ResumePage() {
  const me = await requirePerson();
  const [draft, profile, tailored] = await Promise.all([me.resumes.draft(), me.profile(), me.resumes.tailored()]);
  return (
    <Reading readId={crypto.randomUUID()}>
      <ResumeBuilder
        first={draft}
        inUse={profile.resume}
        countries={countries()}
        tailored={tailored.map(({ document: _, changes, ...made }) => ({ ...made, changes: changes.length }))}
      />
    </Reading>
  );
}
