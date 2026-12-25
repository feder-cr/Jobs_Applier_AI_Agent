import { afterEach, expect, spyOn, test } from "bun:test";
import { log, logFailure } from "./log";
import { refusal } from "./tsenta/fake";

const out = spyOn(console, "log").mockImplementation(() => {});
afterEach(() => out.mockClear());
const line = () => String(out.mock.calls[0]?.[0]);

test("each event is one line of JSON", () => {
  log("applications_refreshed", { count: 3 });
  expect(line()).not.toContain("\n");
  expect(JSON.parse(line())).toMatchObject({ event: "applications_refreshed", count: 3 });
});

test("a failure is logged with its codes and its place, under the id it returns, without its message", () => {
  const error = Object.assign(new Error("Key (email)=(jane.doe@example.com)\nalready exists"), { code: "23505" });
  const id = logFailure("request_failed", error, { path: "/api/v1/keys" });
  expect(JSON.parse(line())).toMatchObject({ id, event: "request_failed", code: "23505", path: "/api/v1/keys" });
  expect(JSON.parse(line()).where).toContain("log.test.ts");
  expect(line()).not.toContain("jane.doe");
});

test("what the API answered shows by its code and request id only", () => {
  logFailure("request_failed", refusal(422, "invalid_answer", { missingFields: ["What is your salary?"] }));
  expect(JSON.parse(line())).toMatchObject({ status: 422, code: "invalid_answer", requestId: "req_fake" });
  expect(line()).not.toContain("salary");
});
