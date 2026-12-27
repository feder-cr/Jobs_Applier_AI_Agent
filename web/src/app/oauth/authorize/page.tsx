import type { Metadata } from "next";
import { ApiError } from "@/contract/errors";
import { readRequest } from "@/server/oauth/authorize";
import { requirePerson } from "@/site/session";
import { AskedWrongly, Consent, Unknown } from "./consent";

export const metadata: Metadata = { title: "Connect an app", robots: { index: false } };

export default async function AuthorizePage({ searchParams }: PageProps<"/oauth/authorize">) {
  const me = await requirePerson();
  const query = new URLSearchParams();
  for (const [name, values] of Object.entries(await searchParams)) {
    for (const value of [values ?? []].flat()) query.append(name, value);
  }
  const asked = await readRequest(query).catch((error) => {
    if (error instanceof ApiError) return error;
    throw error;
  });
  if (asked instanceof ApiError) return <Unknown message={asked.message} />;
  if ("refused" in asked) return <AskedWrongly answer={asked.refused} />;
  return <Consent asked={asked} email={me.email} request={query.toString()} />;
}
