// The version of the site in web/, for both_versions.rs: the addresses that apps call, on a port of this computer, and
// an app made with the protocol's own client, which goes where it is sent.
const from = (path) => import(`${process.env.WEB}/${path}`);
const sdk = (path) => from(`node_modules/@modelcontextprotocol/sdk/dist/esm/client/${path}`);
const { NextRequest } = await from("node_modules/next/server.js");
const { Client } = await sdk("index.js");
const { StreamableHTTPClientTransport } = await sdk("streamableHttp.js");

const routes = {
  "/.well-known/oauth-authorization-server": await from("src/app/.well-known/oauth-authorization-server/route.ts"),
  "/.well-known/oauth-protected-resource": await from("src/app/.well-known/oauth-protected-resource/route.ts"),
  "/.well-known/oauth-protected-resource/mcp": await from("src/app/.well-known/oauth-protected-resource/mcp/route.ts"),
  "/mcp": await from("src/app/mcp/route.ts"),
  "/oauth/decision": await from("src/app/oauth/decision/route.ts"),
  "/oauth/register": await from("src/app/oauth/register/route.ts"),
  "/oauth/token": await from("src/app/oauth/token/route.ts"),
};

const kept = {};
const app = {
  clientMetadata: { client_name: "An app", redirect_uris: ["https://app.example.com/callback"] },
  redirectUrl: "https://app.example.com/callback",
  clientInformation: () => kept.client,
  saveClientInformation: (client) => Object.assign(kept, { client }),
  tokens: () => kept.tokens,
  saveTokens: (tokens) => Object.assign(kept, { tokens }),
  redirectToAuthorization: (url) => Object.assign(kept, { opened: url.search.slice(1) }),
  codeVerifier: () => kept.verifier,
  saveCodeVerifier: (verifier) => Object.assign(kept, { verifier }),
};

/** First without a code, which says what the app opened in the browser. Then with it, to use the tools. */
async function visit({ mcp, code, calls }) {
  const open = () => new StreamableHTTPClientTransport(new URL(mcp), { authProvider: app });
  const client = new Client({ name: "test", version: "1" });
  const transport = open();
  if (!code) {
    const said = await client.connect(transport).then(() => "let in", (error) => error.message);
    return { said, opened: kept.opened };
  }
  await transport.finishAuth(code);
  await client.connect(open());
  // A client that knows the tools holds every answer against what the tool said it would be.
  const { tools } = await client.listTools();
  const answers = [];
  for (const [name, input] of calls) answers.push(await client.callTool({ name, arguments: input }));
  return { version: client.getServerVersion(), tools: tools.length, answers };
}

const site = Bun.serve({
  port: 0,
  hostname: "127.0.0.1",
  async fetch(request) {
    const { pathname } = new URL(request.url);
    if (pathname === "/visit") return Response.json(await visit(await request.json()));
    const answer = routes[pathname]?.[request.method];
    return answer ? answer(new NextRequest(request)) : new Response(null, { status: 405 });
  },
});
console.log(site.port);
