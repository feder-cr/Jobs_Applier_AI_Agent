import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { linkOffered, offeredPlans } from "@/server/ai/computers";
import { offeredWords } from "@/site/ai-work";
import { requirePerson } from "@/site/session";
import { Linked, LinkForm } from "./link-form";

export const metadata: Metadata = { title: "Link a computer", robots: { index: false } };

export default async function LinkPage({ searchParams }: PageProps<"/link">) {
  if (!linkOffered()) notFound();
  const { email } = await requirePerson();
  const { linked, late } = await searchParams;
  const plans = offeredWords(offeredPlans());
  return linked === undefined ? (
    <LinkForm email={email} plans={plans} tooLate={late !== undefined} />
  ) : (
    <Linked plans={plans} />
  );
}
