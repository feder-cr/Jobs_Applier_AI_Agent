"use client";

import { useRouter } from "next/navigation";
import type { Profile } from "@/contract/schema";
import type { Country } from "@/site/countries";
import type { Step } from "@/site/start-steps";
import { DetailsForm } from "@/ui/profile/details-form";
import { ResumeCard } from "@/ui/profile/resume-card";

/** The same forms as on the profile page. Each one done leads to the next that is open, and the last one to the jobs. */
export function StepBody({ step, profile, countries }: { step: Step; profile: Profile; countries: Country[] }) {
  const router = useRouter();
  const onward = () => router.replace("/start", { scroll: false });
  return step === "resume" ? (
    <ResumeCard resume={profile.resume} onUploaded={onward} />
  ) : (
    <DetailsForm details={profile.details} countries={countries} submit="Save and go on" onSaved={onward} />
  );
}
