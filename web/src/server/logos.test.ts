import { afterAll, beforeAll, beforeEach, expect, spyOn, test } from "bun:test";
import { NextRequest } from "next/server";
import { GET } from "../app/logo/[domain]/route";
import { randomSecret } from "./crypto";
import { logoPath } from "./logos";

const DRAWN = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><circle r="4"/></svg>';
const before = { ...process.env };
let service: ReturnType<typeof Bun.serve>;
let asked: URL[] = [];
let referer: string | null = null;
let answer: () => Response | Promise<Response>;
const out = spyOn(console, "log").mockImplementation(() => {});

beforeAll(() => {
  service = Bun.serve({
    port: 0,
    fetch(request) {
      asked.push(new URL(request.url));
      referer = request.headers.get("referer");
      return answer();
    },
  });
  Object.assign(process.env, {
    DATABASE_URL: "postgres://nowhere.example.com/none",
    AIHAWK_SECRET: randomSecret(),
    TSENTA_API_KEY: "sk_test_aihawk",
    SITE_URL: "https://aihawk.example.com",
    LOGOS_CLIENT_ID: "logos_test",
    LOGOS_API_URL: service.url.origin,
  });
});
beforeEach(() => {
  asked = [];
  answer = () => picture("image/svg+xml", DRAWN);
});
afterAll(() => {
  service.stop(true);
  for (const key of Object.keys(process.env)) if (!(key in before)) delete process.env[key];
  Object.assign(process.env, before);
  out.mockRestore();
});

const picture = (kind: string, body: string | Uint8Array<ArrayBuffer>, more: Record<string, string> = {}) =>
  new Response(body, { headers: { "Content-Type": kind, "Cache-Control": "public, max-age=77", ...more } });
const get = (path: string) => {
  const url = new URL(path, "https://aihawk.example.com");
  return GET(new NextRequest(url), { params: Promise.resolve({ domain: url.pathname.split("/")[2] ?? "" }) });
};
const logo = (domain: string) => get(logoPath(domain) ?? "/logo/none");

test("a logo passes through, and is kept for as long as the service says", async () => {
  const found = await logo("Harborlight.example.com");
  expect(found.status).toBe(200);
  expect(await found.text()).toBe(DRAWN);
  expect(found.headers.get("cache-control")).toBe("public, max-age=77");
  expect(Object.fromEntries(asked[0]?.searchParams ?? [])).toEqual({
    publicClientId: "logos_test",
    domain: "harborlight.example.com",
    type: "icon",
    theme: "light",
  });
  expect(referer).toBe("https://aihawk.example.com/");
});

test("a picture with a script in it cannot run it as this site", async () => {
  const policy = (await logo("harborlight.example.com")).headers.get("content-security-policy");
  expect(policy).toContain("default-src 'none'");
  expect(policy).toContain("sandbox");
  expect(policy).not.toContain("allow-scripts");
});

test("a company without a logo gets no drawn letter, and is asked for once a day", async () => {
  answer = () => picture("image/svg+xml", DRAWN, { "x-logolink-cache": "monogram" });
  const none = await logo("harborlight.example.com");
  expect([none.status, none.headers.get("cache-control")]).toEqual([404, "public, max-age=86400"]);
});

test("what is no picture, or a huge one, does not get through", async () => {
  answer = () => picture("text/html; charset=utf-8", "<script>alert(1)</script>");
  expect((await logo("harborlight.example.com")).status).toBe(404);
  answer = () => picture("image/png", new Uint8Array(1024 * 1024 + 1));
  expect((await logo("harborlight.example.com")).status).toBe(404);
  answer = () => picture("image/png", "");
  expect((await logo("harborlight.example.com")).status).toBe(404);
});

test("trouble at the service is asked about again soon, and one of the errors is in the log", async () => {
  answer = () => new Response("no", { status: 429 });
  const refused = await logo("harborlight.example.com");
  expect([refused.status, refused.headers.get("cache-control")]).toEqual([404, "public, max-age=60"]);
  expect(out.mock.calls.flat().join()).toContain('"event":"logo_refused","status":429');
  answer = () => Response.redirect("https://elsewhere.example.com/logo.png");
  expect((await logo("harborlight.example.com")).status).toBe(404);
});

test("only the companies in a list of ours can be asked for", async () => {
  const path = logoPath("harborlight.example.com") ?? "";
  const key = path.split("key=")[1];
  for (const wrong of [
    "/logo/harborlight.example.com",
    "/logo/harborlight.example.com?key=x",
    `/logo/another.example.com?key=${key}`,
  ]) {
    const refused = await get(wrong);
    expect([wrong, refused.status, refused.headers.get("cache-control")]).toEqual([wrong, 404, "no-store"]);
  }
  expect(asked).toEqual([]);
});

test("a web address that is none has no logo, and neither has a site without the service", () => {
  for (const domain of ["", "localhost", "a b.com", "x.com/../y", "-a.com", "a..com", `${"a".repeat(64)}.com`, null]) {
    expect([domain, logoPath(domain)]).toEqual([domain, null]);
  }
  expect(logoPath("xn--bcher-kva.example")).toStartWith("/logo/xn--bcher-kva.example?key=");
  const { LOGOS_CLIENT_ID } = process.env;
  delete process.env.LOGOS_CLIENT_ID;
  expect(logoPath("harborlight.example.com")).toBeNull();
  process.env.LOGOS_CLIENT_ID = LOGOS_CLIENT_ID;
});
