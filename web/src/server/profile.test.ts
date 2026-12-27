import { expect, test } from "bun:test";
import type { Search } from "../contract/schema";
import { db } from "./db";
import { signedInPerson, testServer } from "./testing";

testServer();

const jane = { firstName: "Jane", lastName: "Doe", phone: "+1 312 555 0123", country: "US", postalCode: "60616" };

test("a new profile is empty, says what is missing, and starts with the email they signed in with", async () => {
  const { api } = await signedInPerson();
  const profile = await api.profile();
  expect(profile.details).toMatchObject({ firstName: "", email: "jane.doe@example.com", city: null });
  expect(profile.search).toMatchObject({ titles: [], places: [], postedWithinDays: 14, level: [], payFrom: 0 });
  expect(profile.mail).toEqual({ address: null });
  expect(profile.ready.missing).toEqual(["resume", "details"]);
});

test("a change keeps everything it does not name, and the details are sealed", async () => {
  const { api, person } = await signedInPerson();
  await api.updateProfile({ details: jane, search: { titles: ["Backend Engineer", "backend engineer", " "] } });
  const profile = await api.updateProfile({
    details: { linkedin: "linkedin.com/in/jane-doe-example", city: " Chicago " },
    search: { places: ["Berlin"] },
  });
  expect(profile.details).toMatchObject({
    ...jane,
    city: "Chicago",
    linkedin: "https://linkedin.com/in/jane-doe-example",
  });
  expect(profile.search).toMatchObject({ titles: ["Backend Engineer"], places: ["Berlin"] });
  expect(profile.ready.details).toBe(true);
  const { rows } = await db().query("SELECT details FROM profiles WHERE person_id = $1", [person.id]);
  expect(rows[0].details.includes("Chicago")).toBe(false);
});

test("changes from two devices at once are both kept", async () => {
  const { api } = await signedInPerson();
  await Promise.all([
    api.updateProfile({ details: { firstName: "Jane" } }),
    api.updateProfile({ details: { lastName: "Doe" } }),
    api.updateProfile({ search: { remote: true } }),
  ]);
  const { details, search } = await api.profile();
  expect([details.firstName, details.lastName, search.remote]).toEqual(["Jane", "Doe", true]);
});

test("remote jobs too, said by the terminal, and the ways of working, ticked on the site, never disagree", async () => {
  const { api } = await signedInPerson();
  const after = async (search: Partial<Search>) => {
    const { remote, workplace } = (await api.updateProfile({ search })).search;
    return [remote, workplace];
  };
  expect(await after({ remote: true })).toEqual([true, []]);
  expect(await after({ workplace: ["remote", "hybrid", "onsite"] })).toEqual([true, ["remote", "hybrid", "onsite"]]);
  expect(await after({ remote: true })).toEqual([true, ["remote", "hybrid", "onsite"]]);
  expect(await after({ remote: false })).toEqual([false, []]);
  expect(await after({ workplace: ["hybrid"] })).toEqual([false, ["hybrid"]]);
  expect(await after({ remote: false })).toEqual([false, ["hybrid"]]);
  expect(await after({ remote: true })).toEqual([true, ["hybrid", "remote"]]);
  expect(await after({ titles: ["Nurse"] })).toEqual([true, ["hybrid", "remote"]]);
  expect(await after({ remote: false })).toEqual([false, ["hybrid"]]);
  expect(await after({ remote: true, workplace: ["remote"] })).toEqual([true, ["remote"]]);
  expect(await after({ workplace: [] })).toEqual([false, []]);
});

test("what does not fit is named field by field, and nothing is saved", async () => {
  const { api } = await signedInPerson();
  const update = api.updateProfile({
    details: {
      firstName: "Jane",
      email: "jane",
      phone: "call me",
      country: "XX",
      linkedin: "github.com/jane",
      workAuthorizations: [
        { country: "US", authorized: true, needsSponsorship: false },
        { country: "us", authorized: false, needsSponsorship: false },
      ],
    },
    search: { places: ["B"], postedWithinDays: 90 },
  });
  const error = await update.catch((refused) => refused);
  expect(error).toMatchObject({ status: 422, code: "invalid_details" });
  expect(Object.keys(error.extra.fields).sort()).toEqual([
    "details.country",
    "details.email",
    "details.linkedin",
    "details.phone",
    "details.workAuthorizations",
    "search.places",
    "search.postedWithinDays",
  ]);
  expect((await api.profile()).details.firstName).toBe("");
});

test("a ZIP code is checked where there are ZIP codes, and not asked for where there are none", async () => {
  const { api } = await signedInPerson();
  await expect(api.updateProfile({ details: { ...jane, postalCode: "606" } })).rejects.toMatchObject({ status: 422 });
  const berlin = await api.updateProfile({ details: { ...jane, country: "DE", postalCode: "10115" } });
  expect(berlin.ready.details).toBe(true);
  const missing = await api.updateProfile({ details: { postalCode: "" } });
  expect(missing.ready.details).toBe(false);
  const dubai = await api.updateProfile({ details: { country: "AE" } });
  expect(dubai.ready.details).toBe(true);
});
