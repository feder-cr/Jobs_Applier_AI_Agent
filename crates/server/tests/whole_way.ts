// The version of the site in web/, for whole_way.rs: it does whatever it is asked, until its input ends.
const from = (path) => import(`${process.env.WEB}/${path}`);
const { publicApi } = await from("src/server/api.ts");
const { lookAgainAfter } = await from("src/server/applications/review.ts");
const { idle } = await from("src/server/later.ts");
const { GET } = await from("src/app/api/cron/refresh/route.ts");
const { POST } = await from("src/app/api/payments/route.ts");
const say = console.log;
console.log = () => {}; // the log, which is not what is asked here
lookAgainAfter.splice(0, 3, 1, 1, 1);

const visitor = { ip: "203.0.113.7" };
const params = { params: Promise.resolve({}) };
const said = async (response) => {
  const answer = await response.json();
  if (response.ok) return answer;
  throw { status: response.status, ...answer };
};
const calls = {
  startSignIn: (email) => publicApi.startSignIn(email, visitor),
  verifySignIn: (input) => publicApi.verifySignIn(input, visitor),
  minute: async () => {
    const headers = { authorization: `Bearer ${process.env.CRON_SECRET}` };
    return said(await GET(new Request("https://aihawk.example.com/api/cron/refresh", { headers }), params));
  },
  hear: async (headers, body) => {
    const event = { method: "POST", headers, body };
    return said(await POST(new Request("https://aihawk.example.com/api/payments", event), params));
  },
};
const { port } = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  idleTimeout: 60,
  async fetch(request) {
    const { apiKey, call, input } = await request.json();
    try {
      const does = calls[call] ?? (await publicApi.signedIn(apiKey))[call];
      if (call === "putResume") input[0].bytes = Buffer.from(input[0].bytes, "base64");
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
