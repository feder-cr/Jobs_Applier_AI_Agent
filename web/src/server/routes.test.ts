// Every route there is, so that a new one cannot forget to ask who is there.
import { expect, test } from "bun:test";
import { db } from "./db";
import { readyPerson, testServer } from "./testing";

testServer();

const ANYONE = [
  "/link/approve/route.ts POST", // a form of our own page, with the browser's cookie
  "/link/poll/route.ts POST",
  "/link/start/route.ts POST",
  "/route.ts GET",
  "/sign-in/start/route.ts POST",
  "/sign-in/verify/route.ts POST",
];
const folder = new URL("../app/api/v1", import.meta.url).pathname;
type Route = (request: Request, context: { params: Promise<object> }) => Promise<Response>;

async function routes(): Promise<{ name: string; method: string; route: Route }[]> {
  const found = [];
  for (const file of new Bun.Glob("**/route.ts").scanSync(folder)) {
    if (file.startsWith("[...path]")) continue; // what is at no address at all
    const module = (await import(`${folder}/${file}`)) as Record<string, Route>;
    for (const method of ["GET", "POST", "PUT", "PATCH", "DELETE"]) {
      const route = module[method];
      if (route) found.push({ name: `/${file} ${method}`, method, route });
    }
  }
  return found;
}

test("without a key only the offer, signing in and linking a computer are open", async () => {
  process.env.CHATGPT_PLAN_LINK = "on"; // else there is nothing at the last
  const all = await routes();
  expect(all.length).toBeGreaterThan(30);
  const open = [];
  for (const { name, method, route } of all) {
    const body = method === "GET" ? undefined : "{}";
    const request = new Request("https://aihawk.example.com/api/v1/x", { method, body });
    const answer = await route(request, { params: Promise.resolve({ id: "x", listingId: "x", keyId: "x" }) });
    if (answer.status !== 401) open.push(name);
    expect(answer.headers.get("Cache-Control")).toBe("no-store");
  }
  expect(open.sort()).toEqual(ANYONE);
});

test("a person goes from a job to a deletion over HTTP", async () => {
  const { apiKey, person } = await readyPerson();
  const all = await routes();
  const ask = async (name: string, { body, query = "", ...params }: { body?: object; query?: string; id?: string }) => {
    const found = all.find((route) => route.name === name);
    if (!found) throw new Error(`There is no ${name}.`);
    const request = new Request(`https://aihawk.example.com/api/v1/x${query}`, {
      method: found.method,
      headers: { Authorization: `Bearer ${apiKey}` },
      body: body && JSON.stringify(body),
    });
    const answer = await found.route(request, { params: Promise.resolve(params) });
    return { status: answer.status, body: answer.status === 204 ? null : await answer.json() };
  };
  const jobs = await ask("/jobs/route.ts GET", {
    query: "?title=backend%20engineer&place=Austin&place=Berlin&limit=5",
  });
  expect(jobs.body.jobs).toHaveLength(2);
  const apply = { requestId: "0b0e3b57-5f3a-4d0e-9a53-0d6f5d1f6a11", jobs: [{ listingId: "job_austin" }] };
  const applied = await ask("/applications/route.ts POST", { body: apply });
  expect(applied).toMatchObject({ status: 200, body: { results: [{ ok: true }] } });
  const { applicationId } = applied.body.results[0].application;
  const listed = await ask("/applications/route.ts GET", { query: "?status=sending&limit=1" });
  expect(listed.body.applications).toMatchObject([{ applicationId }]);
  const review = await ask("/applications/[id]/review/route.ts GET", { id: applicationId });
  expect([review.status, review.body.code]).toEqual([409, "not_waiting"]);
  expect(await ask("/inbox/route.ts GET", {})).toMatchObject({ status: 200, body: { messages: [] } });
  const account = await ask("/account/route.ts GET", {});
  expect(account.body).toMatchObject({ applicationsLeft: { total: 24 }, packsOnSale: false });
  const pack = await ask("/purchases/route.ts POST", { body: { applications: 100 } });
  expect(pack).toMatchObject({ status: 503, body: { code: "packs_not_on_sale" } });
  expect((await ask("/purchases/route.ts POST", { body: { applications: 7 } })).status).toBe(400);
  expect((await ask("/data/route.ts DELETE", {})).status).toBe(204);
  expect((await db().query("SELECT 1 FROM applications WHERE person_id = $1", [person.id])).rowCount).toBe(0);
});
