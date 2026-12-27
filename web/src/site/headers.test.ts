import { expect, test } from "bun:test";
import { NextRequest } from "next/server";
import nextConfig from "../../next.config";
import { config, proxy } from "../proxy";
import { contentPolicy, LOGOS, SECURITY_HEADERS } from "./headers";

const policy = (path = "/jobs", dev = false) =>
  new Map(
    contentPolicy("abc123", { path, dev })
      .split("; ")
      .map((part) => {
        const [name = "", ...values] = part.split(" ");
        return [name, values.join(" ")] as const;
      }),
  );

test("a page takes nothing from another site but logos and cannot be framed", () => {
  const rules = policy();
  expect(rules.get("img-src")).toBe(`'self' data: blob: ${LOGOS}`);
  rules.delete("img-src");
  expect([...rules.values()].join(" ")).not.toMatch(/https?:|\*|unsafe-(inline|eval)/);
  expect(rules.get("default-src")).toBe("'self'");
  expect(rules.get("script-src")).toBe("'self' 'nonce-abc123' 'strict-dynamic'");
  expect(rules.get("connect-src")).toBe("'self'");
  expect(rules.get("frame-ancestors")).toBe("'none'");
  expect(rules.get("base-uri")).toBe("'none'");
  expect(rules.get("object-src")).toBe("'none'");
});

test("the one style attribute let in is display:none", () => {
  const hash = new Bun.CryptoHasher("sha256").update("display:none").digest("base64");
  expect(policy().get("style-src-attr")).toBe(`'unsafe-hashes' 'sha256-${hash}'`);
  expect(policy().get("style-src")).toBe("'self' 'nonce-abc123'");
});

test("only the consent page may send its form on to another app", () => {
  expect(policy("/jobs").get("form-action")).toBe("'self'");
  expect(policy("/applications/oauth/").get("form-action")).toBe("'self'");
  expect(policy("/oauth/authorize").has("form-action")).toBe(false);
});

test("what development needs is not in a build", () => {
  expect(policy("/jobs", true).get("script-src")).toContain("'unsafe-eval'");
  expect(policy("/jobs", false).get("script-src")).not.toContain("'unsafe-eval'");
});

test("every answer carries the security headers", async () => {
  const [all] = (await nextConfig.headers?.()) ?? [];
  expect(all).toEqual({ source: "/:path*", headers: SECURITY_HEADERS });
  const byName = Object.fromEntries(SECURITY_HEADERS.map(({ key, value }) => [key, value]));
  expect(byName["X-Content-Type-Options"]).toBe("nosniff");
  expect(byName["X-Frame-Options"]).toBe("DENY");
  expect(Number(/max-age=(\d+)/.exec(byName["Strict-Transport-Security"] ?? "")?.[1])).toBeGreaterThan(31_536_000);
});

test("each page has a nonce of its own, and the visitor cannot say where they are", () => {
  const visit = () =>
    proxy(
      new NextRequest("https://aihawk.example.com/jobs?place=Lyon", {
        headers: { "x-aihawk-path": "/somewhere/else" },
      }),
    );
  const [one, two] = [visit(), visit()];
  const nonce = (response: Response) =>
    /'nonce-([^']+)'/.exec(response.headers.get("Content-Security-Policy") ?? "")?.[1] ?? "";
  expect(nonce(one)).toHaveLength(24);
  expect(nonce(one)).not.toBe(nonce(two));
  expect(one.headers.get("x-middleware-request-x-aihawk-path")).toBe("/jobs?place=Lyon");
  expect(one.headers.get("x-middleware-request-content-security-policy")).toContain(nonce(one));
});

test("pages go through the policy; the API, the agents' address and files do not", () => {
  const matches = (path: string) => config.matcher.some((source) => new RegExp(`^${source}$`).test(path));
  for (const path of ["/", "/jobs", "/applications/app_1/review", "/oauth/authorize", "/apiary"]) {
    expect([path, matches(path)]).toEqual([path, true]);
  }
  for (const path of [
    "/api/v1/jobs",
    "/mcp",
    "/.well-known/x",
    "/_next/static/a.js",
    "/hawk.svg",
    "/profile/resume.pdf",
  ]) {
    expect([path, matches(path)]).toEqual([path, false]);
  }
});

test("no page uses next/image: it writes a style on its images, which the policy refuses in a build", async () => {
  const root = new URL("..", import.meta.url).pathname;
  const users = [];
  for await (const file of new Bun.Glob("{app,ui}/**/*.tsx").scan(root))
    if ((await Bun.file(root + file).text()).includes('"next/image"')) users.push(file);
  expect(users).toEqual([]);
});
