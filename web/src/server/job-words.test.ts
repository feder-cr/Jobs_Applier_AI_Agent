import { expect, test } from "bun:test";
import { placeOf, salaryOf } from "./job-words";

const pay = (salaryMin: number | null, salaryMax: number | null, salaryPeriod: string | null, salaryCurrency = "USD") =>
  salaryOf({ salaryMin, salaryMax, salaryPeriod, salaryCurrency });

test("pay is said the way people say it", () => {
  expect(pay(120_000, 150_000, "yearly")).toBe("$120k to $150k a year");
  expect(pay(127_500, 127_500, "yearly")).toBe("$127.5k a year");
  expect(pay(25, 30.5, "hourly")).toBe("$25 to $30.5 an hour");
  expect(pay(60_000, null, "yearly", "EUR")).toBe("From €60k a year");
  expect(pay(null, 4500, "monthly", "GBP")).toBe("Up to £4,500 a month");
  expect(pay(9000, 12_000, null, "")).toBe("9,000 to 12k");
  expect(pay(null, null, "yearly")).toBeNull();
  expect(pay(0, 0, "yearly")).toBeNull();
});

test("a place is said once, without the holes in it", () => {
  expect(placeOf("Sedgemoor, Weston-Super-Mare, , United Kingdom", ["GB"])).toBe(
    "Sedgemoor, Weston-Super-Mare, United Kingdom",
  );
  expect(placeOf("Muscat, Muscat, Oman", ["OM"])).toBe("Muscat, Oman");
  expect(placeOf("SAU,,", ["SA"])).toBe("Saudi Arabia");
  expect(placeOf("Worthing, GB-WSX, GBR", ["GB"])).toBe("Worthing, United Kingdom");
  expect(placeOf("Waltham Abbey, England, GB", ["GB"])).toBe("Waltham Abbey, England, United Kingdom");
  expect(placeOf("Los Angeles, CA", ["US", "CA"])).toBe("Los Angeles, CA");
  // California is not Canada, and New York City is not the whole country.
  expect(placeOf("CA", ["US"])).toBe("CA");
  expect(placeOf("NYC", ["US"])).toBe("NYC");
  expect(placeOf(" , ", ["US"])).toBe("");
});
