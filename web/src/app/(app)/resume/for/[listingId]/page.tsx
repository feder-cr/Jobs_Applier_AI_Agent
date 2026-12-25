import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { attempt } from "@/site/answer";
import { countries } from "@/site/countries";
import { requirePerson } from "@/site/session";
import { ButtonLink } from "@/ui/button";
import { Command } from "@/ui/copy";
import { Live } from "@/ui/live";
import { Message } from "@/ui/message";
import { Reading } from "@/ui/reading";
import { Tailored } from "./tailored";

export const metadata: Metadata = { title: "Resume for one job" };

export default async function TailoredPage({ params }: PageProps<"/resume/for/[listingId]">) {
  const listingId = decodeURIComponent((await params).listingId);
  const me = await requirePerson();
  const [tailored, job] = await Promise.all([me.resumes.tailored(), attempt(() => me.job(listingId))]);
  const made = tailored.find((one) => one.listingId === listingId);
  if (made) {
    return (
      <Reading readId={crypto.randomUUID()}>
        <Tailored
          made={made}
          own={(await me.resumes.draft()).document}
          countries={countries()}
          prepared={job.ok && job.value.application !== null}
        />
      </Reading>
    );
  }
  if (!job.ok && job.code === "job_not_found") notFound();
  const name = job.ok ? `${job.value.title} at ${job.value.company}` : "this job";
  return (
    <>
      <Live version={listingId} moving />
      <Message
        title="No resume for this job yet"
        action={
          <>
            <ButtonLink href="/jobs" look="main">
              Jobs
            </ButtonLink>
            <ButtonLink href="/connect">Connect your AI</ButtonLink>
          </>
        }
      >
        <p>
          Your AI can fit your resume to {name}. Open the job and press Tailor resume, or say this to the Claude or
          ChatGPT you connected. It shows up here, and nothing is used before you say so.
        </p>
        <div className="mt-4">
          <Command prompt={false}>{`Use AIHawk to propose a resume for the job ${listingId}.`}</Command>
        </div>
      </Message>
    </>
  );
}
