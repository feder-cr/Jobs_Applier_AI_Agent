// For tests of the server: a real Postgres database made for one test file and dropped after it, and in memory the API
// that jobs and applications go through and the mailbox our emails arrive in.
//
//   testServer();
//   test("...", async () => {
//     const { api, service } = await signedInPerson();
import { afterAll, beforeAll, spyOn } from "bun:test";
import { randomUUID } from "node:crypto";
import { Client } from "pg";
import { migrate } from "../../db/migrate";
import type { PersonApi } from "../contract/api";
import { personApi } from "./api";
import { randomSecret } from "./crypto";
import { closeDb, db } from "./db";
import type { Email } from "./email";
import { createKey, findKey, type Person } from "./keys";
import { replaceService } from "./tsenta/client";
import { FakeMail, FakeService } from "./tsenta/fake";

export { FakeService, inventedForm, inventedJob, refusal } from "./tsenta/fake";

/** The Postgres that tests make their databases on. The default is the one on this computer. */
const POSTGRES = process.env.TEST_DATABASE_URL ?? "postgres://127.0.0.1:5432/postgres";

const services = new Map<string, FakeService>();
/** The mail of everyone in the test file, as the API lists it. */
export const mail = new FakeMail();

/** Call it once, at the top of a test file. */
export function testServer(): void {
  const name = `aihawk_test_${randomUUID().replaceAll("-", "")}`;
  const before = { ...process.env };

  beforeAll(async () => {
    await onPostgres(`CREATE DATABASE ${name}`);
    const url = new URL(POSTGRES);
    url.pathname = `/${name}`;
    // All of them, so that nothing in a developer's .env.local reaches a test.
    for (const name of Object.keys(process.env)) if (/^(EMAIL|LOGOS|PAYMENTS)_/.test(name)) delete process.env[name];
    Object.assign(process.env, {
      DATABASE_URL: url.href,
      AIHAWK_SECRET: randomSecret(),
      TSENTA_API_KEY: "sk_test_aihawk",
      TSENTA_API_URL: "https://service.example.com/v1",
      SITE_URL: "https://aihawk.example.com",
      CRON_SECRET: "a-secret-for-the-tests",
      LOGOS_CLIENT_ID: "logos_test",
    });
    await migrate(url.href);
    replaceService({
      service(personId) {
        const service = services.get(personId);
        if (!service) throw new Error("A test reached for someone it did not make.");
        return service;
      },
      mail: mail.read,
    });
  });

  afterAll(async () => {
    await closeDb();
    await onPostgres(`DROP DATABASE IF EXISTS ${name} WITH (FORCE)`);
    for (const key of Object.keys(process.env)) if (!(key in before)) delete process.env[key];
    Object.assign(process.env, before);
  });
}

export interface SignedInPerson {
  person: Person;
  api: PersonApi;
  /** The AIHawk key they are signed in with. */
  apiKey: string;
  /** What the API does for them. */
  service: FakeService;
}

/** Someone who signed in a moment ago and has done nothing yet. */
export async function signedInPerson(email = "jane.doe@example.com"): Promise<SignedInPerson> {
  const id = randomUUID();
  // The mailbox is made up, so that each test of a file can have a Jane of its own.
  await db().query("INSERT INTO people (id, email, mailbox, terms_version) VALUES ($1::text::uuid, $2, $1, 'test')", [
    id,
    email,
  ]);
  return withKey(id);
}

/** Someone who is in the database already, on one more device. */
export async function withKey(id: string): Promise<SignedInPerson> {
  const service = services.get(id) ?? new FakeService(id, mail);
  services.set(id, service);
  const { apiKey } = await createKey(id, "A test", "person");
  const person = (await findKey(apiKey, "person")) as Person;
  return { person, api: personApi(person), apiKey, service };
}

/** Someone who can apply: with details and a resume. */
export async function readyPerson(email?: string): Promise<SignedInPerson> {
  const someone = await signedInPerson(email);
  await makeReady(someone.api);
  return someone;
}

export async function makeReady(api: PersonApi): Promise<void> {
  await api.updateProfile({
    details: { firstName: "Jane", lastName: "Doe", phone: "+1 312 555 0123", country: "US", postalCode: "60616" },
  });
  await api.putResume({ bytes: inventedPdf(), fileName: "Jane-Doe.pdf" });
}

/**
 * The emails of a test file, in the order they were sent. Call it once, at the top. What is in `mishaps` happens to the
 * next ones in turn: they are answered with that status, and do not arrive.
 */
export function outbox() {
  const box = { sent: [] as (Omit<Email, "key"> & { key: string | null })[], mishaps: [] as number[] };
  let network: ReturnType<typeof spyOn>;
  beforeAll(() => {
    Object.assign(process.env, { EMAIL_API_KEY: "re_test", EMAIL_FROM: "AIHawk <code@aihawk.example.com>" });
    network = spyOn(globalThis, "fetch").mockImplementation((async (url: URL, { headers, body }: RequestInit) => {
      if (String(url) !== "https://api.resend.com/emails") throw new Error(`A test reached for ${url}.`);
      const status = box.mishaps.shift();
      if (status) return Response.json({ name: "refused" }, { status });
      const { to, subject, text } = JSON.parse(String(body));
      box.sent.push({ to: to[0], subject, text, key: new Headers(headers).get("Idempotency-Key") });
      return Response.json({ id: randomUUID() });
    }) as unknown as typeof fetch);
  });
  afterAll(() => network.mockRestore());
  return box;
}

async function onPostgres(sql: string): Promise<void> {
  const client = new Client({ connectionString: POSTGRES });
  await client.connect();
  try {
    await client.query(sql);
  } finally {
    await client.end();
  }
}

/** A PDF of one page with these lines on it, for tests that need a resume. */
export function inventedPdf(lines: string[] = INVENTED_RESUME): Uint8Array<ArrayBuffer> {
  const words = (line: string) => line.replace(/[\\()]/g, "\\$&");
  const text = `BT /F1 11 Tf 14 TL 60 740 Td ${lines.map((line) => `(${words(line)}) Tj T*`).join("\n")} ET`;
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    `<< /Length ${text.length} >>\nstream\n${text}\nendstream`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  ];
  let pdf = "%PDF-1.4\n";
  const starts = objects.map((object, at) => {
    const start = pdf.length;
    pdf += `${at + 1} 0 obj\n${object}\nendobj\n`;
    return String(start).padStart(10, "0");
  });
  const table = starts.map((start) => `${start} 00000 n \n`).join("");
  pdf += `xref\n0 6\n0000000000 65535 f \n${table}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n${pdf.length}\n%%EOF\n`;
  return new Uint8Array(Buffer.from(pdf, "latin1"));
}

const INVENTED_RESUME = [
  "Jane Doe",
  "jane.doe@example.com | +1 312 555 0123 | linkedin.com/in/jane-doe-example",
  "Experience",
  "Backend Engineer, Harborlight, Jan 2021 - Present",
  "- Built the booking service that 40 teams use every day.",
  "Software Developer, Paper Lantern, Jun 2017 - Dec 2020",
  "- Kept the print queue running through three moves.",
];
