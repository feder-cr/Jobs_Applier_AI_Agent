import { afterAll, beforeAll, expect, spyOn, test } from "bun:test";
import http, { type RequestListener, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { isDocumentUrl, isPublic, readDocument } from "./document";

let server: Server;
let answer: RequestListener;
let asked = 0;

beforeAll(async () => {
  server = http.createServer((request, response) => {
    asked++;
    answer(request, response);
  });
  await new Promise<void>((ready) => server.listen(0, "127.0.0.1", ready));
});
afterAll(() => void server.close());

/** Reads from the server above, in place of the https one the address names. */
const read = () =>
  readDocument("https://app.example.com/client.json", (_url, { signal, headers }) =>
    http.request(`http://127.0.0.1:${(server.address() as AddressInfo).port}/`, { signal, headers }),
  );

test("a document is read when it is a short JSON answer", async () => {
  answer = (_, response) => response.setHeader("content-type", "application/json").end('{"client_name":"An app"}');
  expect(await read()).toEqual({ client_name: "An app" });
});

test("a redirect is not followed", async () => {
  asked = 0;
  answer = (_, response) => response.writeHead(302, { location: "/elsewhere" }).end();
  await expect(read()).rejects.toThrow("answered 302");
  expect(asked).toBe(1);
});

test("a page, a broken document and an endless one are refused", async () => {
  answer = (_, response) => response.setHeader("content-type", "text/html").end("{}");
  await expect(read()).rejects.toThrow("not JSON");
  answer = (_, response) => response.setHeader("content-type", "application/json").end("{");
  await expect(read()).rejects.toThrow("not JSON");
  answer = (_, response) => {
    response.setHeader("content-type", "application/json");
    const more = setInterval(() => response.write(" ".repeat(8 * 1024)), 1);
    response.on("close", () => clearInterval(more));
  };
  await expect(read()).rejects.toThrow("too large");
});

test("a server that takes too long is left", async () => {
  const soon = AbortSignal.timeout(50);
  const timeout = spyOn(AbortSignal, "timeout").mockReturnValue(soon);
  answer = (_, response) => void response.setHeader("content-type", "application/json").write("{");
  await expect(read()).rejects.toThrow();
  expect(timeout).toHaveBeenCalledWith(5000);
  timeout.mockRestore();
});

test("a name that leads to this computer is not connected to", async () => {
  // Every computer answers for localhost by itself, so this asks nobody.
  await expect(readDocument("https://localhost/client.json")).rejects.toThrow("private address");
});

test("only addresses of the public internet are public", () => {
  const v4 = (address: string) => isPublic({ address, family: 4 });
  const v6 = (address: string) => isPublic({ address, family: 6 });
  for (const address of ["8.8.8.8", "104.18.2.1", "172.32.0.1"])
    expect([address, v4(address)]).toEqual([address, true]);
  for (const address of [
    "0.0.0.0",
    "10.1.2.3",
    "100.64.0.1",
    "127.0.0.1",
    "169.254.169.254",
    "172.16.0.1",
    "192.168.1.1",
    "198.18.0.1",
    "224.0.0.1",
    "255.255.255.255",
  ])
    expect([address, v4(address)]).toEqual([address, false]);
  expect(v6("2606:4700::1")).toBe(true);
  for (const address of [
    "::",
    "::1",
    "::ffff:127.0.0.1",
    "64:ff9b::a00:1",
    "fc00::1",
    "fe80::1",
    "ff02::1",
    "2001:db8::1",
    "2001::1",
    "2002:7f00:1::",
  ])
    expect([address, v6(address)]).toEqual([address, false]);
});

test("a client id is an address only when it is https and written one way", () => {
  expect(isDocumentUrl("https://app.example.com/oauth/client.json")).toBe(true);
  for (const address of [
    "http://app.example.com/client.json",
    "https://app.example.com",
    "https://app.example.com/",
    "https://app.example.com/a/../client.json",
    "https://APP.example.com/client.json",
    "https://app.example.com:443/client.json",
    "https://app.example.com/client.json#here",
    "https://jane@app.example.com/client.json",
    "https://127.0.0.1/client.json",
    "https://[::1]/client.json",
    "https://localhost/client.json",
    `https://app.example.com/${"a".repeat(500)}`,
  ])
    expect([address, isDocumentUrl(address)]).toEqual([address, false]);
});
