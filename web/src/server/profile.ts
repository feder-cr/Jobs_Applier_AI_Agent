import type { Details, Profile, ProfilePatch, Search } from "../contract/schema";
import { open, seal } from "./crypto";
import { db, transaction } from "./db";
import { complete, EMPTY_SEARCH, emptyDetails, patched } from "./details";
import type { Person } from "./keys";

interface Row {
  details: Buffer | null;
  search: Partial<Search> | null;
  inbox_address: string | null;
  file_name: string | null;
  bytes: number;
  created_at: Date;
}

/** Everything the server knows about someone. Nothing is missing from it: what they have not said yet is empty. */
export async function readProfile(person: Person): Promise<Profile> {
  const { rows } = await db().query<Row>(
    `SELECT profiles.*, resume_versions.file_name, resume_versions.bytes, resume_versions.created_at
     FROM profiles LEFT JOIN resume_versions ON resume_versions.id = profiles.resume_version_id
     WHERE profiles.person_id = $1`,
    [person.id],
  );
  const row = rows[0];
  const details = detailsOf(person, row?.details ?? null);
  const resume = row?.file_name
    ? { fileName: row.file_name, bytes: row.bytes, uploadedAt: row.created_at.toISOString() }
    : null;
  const ready = { resume: resume !== null, details: complete(details) };
  const missing = (["resume", "details"] as const).filter((part) => !ready[part]);
  return {
    details,
    resume,
    search: { ...EMPTY_SEARCH, ...row?.search },
    mail: { address: row?.inbox_address ?? null },
    ready: { ...ready, missing },
  };
}

function detailsOf(person: Person, sealed: Buffer | null): Details {
  const saved = sealed ? (JSON.parse(open("details", person.id, sealed).toString()) as Partial<Details>) : {};
  const details = { ...emptyDetails(person.email), ...saved };
  return { ...details, email: details.email || person.email };
}

export async function updateProfile(person: Person, patch: ProfilePatch): Promise<Profile> {
  await changeProfile(person, () => patch);
  return readProfile(person);
}

/** Changes details and wishes, one change after the other, so that two devices do not undo each other. */
export async function changeProfile(
  person: Person,
  change: (now: { details: Details; search: Search }) => ProfilePatch,
): Promise<void> {
  await transaction(async (on) => {
    await on.query("INSERT INTO profiles (person_id) VALUES ($1) ON CONFLICT DO NOTHING", [person.id]);
    const { rows } = await on.query<Pick<Row, "details" | "search">>(
      "SELECT details, search FROM profiles WHERE person_id = $1 FOR UPDATE",
      [person.id],
    );
    const now = {
      details: detailsOf(person, rows[0]?.details ?? null),
      search: { ...EMPTY_SEARCH, ...rows[0]?.search },
    };
    const { details, search } = patched(now, change(now));
    await on.query("UPDATE profiles SET details = $2, search = $3, updated_at = now() WHERE person_id = $1", [
      person.id,
      seal("details", person.id, JSON.stringify(details)),
      JSON.stringify(search),
    ]);
  });
}
