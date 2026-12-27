import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { planOffered } from "@/server/ai/computers";
import { requirePerson } from "@/site/session";
import { Linked, LinkForm } from "./link-form";

export const metadata: Metadata = { title: "Link a computer", robots: { index: false } };

export default async function LinkPage({ searchParams }: PageProps<"/link">) {
  if (!planOffered()) notFound();
  const { email } = await requirePerson();
  const { linked, late } = await searchParams;
  return linked === undefined ? <LinkForm email={email} tooLate={late !== undefined} /> : <Linked />;
}
