// The version of the site in web/, for both_versions.rs: it does for a person whatever it is asked, until its input ends.
const from = (path) => import(`${process.env.WEB}/${path}`);
const { personApi } = await from("src/server/api.ts");
const { refreshDue } = await from("src/server/applications/refresh.ts");
const { lookAgainAfter } = await from("src/server/applications/review.ts");
const { failureWords, refusalOf } = await from("src/server/applications/words.ts");
const { findKey } = await from("src/server/keys.ts");
const { idle } = await from("src/server/later.ts");
const say = console.log;
console.log = () => {}; // the log, which is not what is asked here
lookAgainAfter.splice(0, 3, 1, 1, 1);

const calls = {
  refresh: () => refreshDue(),
  failureWords: (failures) => failures.map((one) => failureWords(one)),
  refusals: (codes) => codes.map((code) => refusalOf(code)),
};
const { port } = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  async fetch(request) {
    const { apiKey, call, input } = await request.json();
    try {
      const does = calls[call] ?? personApi(await findKey(apiKey, "person"))[call];
      const value = (await does(...input)) ?? null;
      await idle();
      return Response.json({ value });
    } catch ({ status, code, message, extra, stack }) {
      return Response.json({ refused: { status, code: code ?? stack, message, extra } });
    }
  },
});
say(port);
for await (const _ of Bun.stdin.stream());
process.exit();
