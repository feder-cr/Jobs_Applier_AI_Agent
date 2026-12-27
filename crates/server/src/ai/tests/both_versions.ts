// The version of the site in web/, for both_versions.rs: it does what a line asks for, and says what came of it in a line.
import { createInterface } from "node:readline";

const from = (path) => import(`${process.env.WEB}/${path}`);
const { readOutput } = await from("src/ai-tasks/tasks.ts");
const { askable } = await from("src/server/ai/answer.ts");
const { checkDrafts } = await from("src/server/ai/drafts.ts");
const { answerDraftsFor, scoresFor } = await from("src/server/ai/index.ts");
const { approveLink, findLink, greet, nextTask, pollLink, startLink, takeResult } = await from("src/server/ai/link.ts");
const { helloInput } = await from("src/server/ai/link-http.ts");
const { fitted } = await from("src/server/ai/tailor.ts");
const { publicApi } = await from("src/server/api.ts");
const { closeDb } = await from("src/server/db.ts");
const { findKey } = await from("src/server/keys.ts");

const person = (key) => findKey(key, "person");
const computer = (key) => findKey(key, "computer");
const ai = async (key) => (await publicApi.signedIn(key)).ai;

const calls = {
  begin: ({ device, place }) => startLink({ device, place }, { ip: "203.0.113.7" }),
  find: async ({ key, code }) => findLink(await person(key), code),
  approve: async ({ key, code }) => approveLink(await person(key), code),
  poll: ({ secret }) => pollLink(secret),
  greet: async ({ key, hello }) => greet(await computer(key), helloInput.parse(hello)),
  status: async ({ key }) => (await ai(key)).status(),
  start: async ({ key, input }) => (await ai(key)).start(input),
  task: async ({ key, task }) => (await ai(key)).task(task),
  next: async ({ key }) => nextTask(await computer(key), new AbortController().signal, 0),
  end: async ({ key, task, result }) => takeResult(await computer(key), task, result),
  kept: async ({ key, application, listings }) => ({
    scores: Object.fromEntries(await scoresFor(await person(key), listings)),
    drafts: Object.fromEntries(await answerDraftsFor(await person(key), application)),
    tailored: await (await publicApi.signedIn(key)).resumes.tailored(),
  }),
  fitted: ({ resume, outputs }) => outputs.map((output) => fitted(resume, readOutput("tailor_resume", output))),
  checked: ({ fields, drafts }) => drafts.map((draft) => checkDrafts(fields, [draft])),
  askable: ({ fields, workAuthorizations }) => askable(fields, { workAuthorizations }).map(({ fieldId }) => fieldId),
};

for await (const line of createInterface({ input: process.stdin })) {
  const { call, ...given } = JSON.parse(line);
  let answer;
  try {
    answer = { ok: (await calls[call](given)) ?? null };
  } catch (error) {
    if (!error.code) throw error;
    answer = { refused: { status: error.status, code: error.code, message: error.message } };
  }
  console.log(JSON.stringify(answer));
}
await closeDb();
process.exit(0);
