import { expect, test } from "bun:test";
import { publicApi } from "./api";
import { db } from "./db";
import { countAgainst, nearby, uncount, visitorOf } from "./limits";
import { signedInPerson, testServer, withKey } from "./testing";

testServer();

const allowed = async (times: number, count: () => Promise<unknown>) => {
  const answers = await Promise.allSettled(Array.from({ length: times }, count));
  return answers.filter(({ status }) => status === "fulfilled").length;
};

test("exactly as many as allowed pass, also when they come at once", async () => {
  expect(await allowed(45, () => countAgainst("search", "jane"))).toBe(12);
  expect(await allowed(30, () => countAgainst("sign_in_start", "192.0.2.1"))).toBe(20);
  expect(await allowed(70, () => countAgainst("sign_in_verify", "192.0.2.1"))).toBe(60);
});

test("each person and each limit has a count of its own", async () => {
  await allowed(31, () => countAgainst("search", "one"));
  await countAgainst("search", "two");
  await countAgainst("person", "one");
});

test("several at once count as many, and what did not happen can be taken off again", async () => {
  await countAgainst("jobs_sent", "one", 25);
  await countAgainst("jobs_sent", "one", 25);
  await expect(countAgainst("jobs_sent", "one")).rejects.toMatchObject({ status: 429 });
  for (let time = 0; time < 2; time++) await uncount("jobs_sent", "one");
  await countAgainst("jobs_sent", "one");
});

test("the refusal says how long to wait, and the count starts again after that", async () => {
  await allowed(20, () => countAgainst("sign_in_start", "198.51.100.7"));
  const refused = await countAgainst("sign_in_start", "198.51.100.7").catch((error) => error);
  expect(refused).toMatchObject({ status: 429, code: "rate_limited", extra: { retryAfterSeconds: 3600 } });
  expect(refused.message).toBe("Too many requests. Try again in 60 minutes.");
  await db().query("UPDATE rate_limits SET ends_at = now() WHERE key = 'sign_in_start:198.51.100.7'");
  expect(await allowed(30, () => countAgainst("sign_in_start", "198.51.100.7"))).toBe(20);
});

test("a person has 300 requests a minute, over all of their devices", async () => {
  const { apiKey, person } = await signedInPerson();
  const other = await withKey(person.id);
  await db().query("INSERT INTO rate_limits VALUES ($1, 298, now() + interval '30 seconds')", [`person:${person.id}`]);
  expect(await publicApi.signedIn(apiKey)).not.toBeNull();
  expect(await publicApi.signedIn(other.apiKey)).not.toBeNull();
  await expect(publicApi.signedIn(apiKey)).rejects.toMatchObject({ status: 429 });
});

test("a visitor is known by the platform's header alone", () => {
  const ip = (headers: Record<string, string>) => visitorOf(new Headers(headers)).ip;
  expect(ip({ "x-vercel-forwarded-for": "203.0.113.9", "x-forwarded-for": "198.51.100.1" })).toBe("203.0.113.9");
  expect(ip({ "x-forwarded-for": "198.51.100.1", "x-real-ip": "198.51.100.1" })).toBe("unknown");
  expect(ip({ "x-vercel-forwarded-for": "::ffff:203.0.113.9" })).toBe("203.0.113.9");
});

test("one IPv6 network is one visitor", () => {
  const ip = (address: string) => visitorOf(new Headers({ "x-vercel-forwarded-for": address })).ip;
  expect(ip("2001:db8:0:7:aaaa::1")).toBe("2001:db8:0:7::/64");
  expect(ip("2001:0DB8::7:1:2:3:4")).toBe("2001:db8:0:7::/64");
  expect(ip("2001:db8::1")).toBe("2001:db8:0:0::/64");
  expect(ip("::1")).toBe("0:0:0:0::/64");
  expect(nearby({ ip: ip("2001:db8:0:7:aaaa::1") })).toBe("2001:db8:0::/48");
  expect(nearby({ ip: "203.0.113.9" })).toBe("203.0.113.9");
});
