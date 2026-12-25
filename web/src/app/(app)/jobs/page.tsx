import type { Metadata } from "next";
import { handOff, SCORE_WORDS } from "@/ai-tasks/links";
import { attempt } from "@/site/answer";
import { askFor, readSearch, savedSearch } from "@/site/job-search";
import { myAccount, requirePerson } from "@/site/session";
import { JobDesk } from "./job-desk";

export const metadata: Metadata = { title: "Jobs" };
/** Their AI works after the answer to the press that asked for it, in the same call. */
export const maxDuration = 300;

export default async function JobsPage({ searchParams }: PageProps<"/jobs">) {
  const me = await requirePerson();
  const params = new URLSearchParams();
  for (const [name, value] of Object.entries(await searchParams)) {
    for (const one of [value ?? []].flat()) params.append(name, one);
  }
  const profile = await me.profile();
  const saved = savedSearch(profile.search);
  const wanted = readSearch(params) ?? saved;
  const [found, account, ai] = await Promise.all([
    attempt(() => me.searchJobs(askFor(wanted))),
    myAccount(),
    me.ai.status(),
  ]);
  return (
    <JobDesk
      wanted={wanted}
      saved={saved}
      found={found}
      left={account?.applicationsLeft ?? null}
      packsOnSale={account?.packsOnSale ?? false}
      missing={profile.ready.missing}
      ai={ai.active !== null}
      claude={handOff(SCORE_WORDS)}
    />
  );
}
