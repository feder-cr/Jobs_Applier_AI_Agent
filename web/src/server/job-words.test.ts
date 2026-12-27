import { expect, test } from "bun:test";
import { placeOf, salaryOf } from "./job-words";
import { countryOfCode } from "./places";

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
  // In a job of both countries nobody can tell which one it is.
  expect(placeOf("Suite 4, Los Angeles, CA", ["US", "CA"])).toBe("Suite 4, Los Angeles, CA");
  expect(placeOf("Toronto, Ontario, CA", ["CA"])).toBe("Toronto, Ontario, Canada");
  expect(placeOf("Paris, FR", ["FR"])).toBe("Paris, France");
  expect(placeOf("Singapore, SGP", ["SG"])).toBe("Singapore");
  expect(placeOf("United States, USA", ["US"])).toBe("United States");
});

test("three letters name one country, also in a job of many", () => {
  const places = ["Shanghai, CHN", "Dubai, ARE", "Vienna, AUT", "Dublin, IRL", "Warsaw, POL", "Lisbon, PRT"];
  expect(places.map((place) => placeOf(place, ["CH", "CN", "AR", "AE", "AT", "AU", "IR", "IE", "PL", "PT"]))).toEqual([
    "Shanghai, China",
    "Dubai, United Arab Emirates",
    "Vienna, Austria",
    "Dublin, Ireland",
    "Warsaw, Poland",
    "Lisbon, Portugal",
  ]);
  expect(["USA", "GBR", "ZWE", "DEU", "MEX", "DNK", "SWE", "XXX"].map(countryOfCode)).toEqual([
    ..."US GB ZW DE MX DK SE".split(" "),
    null,
  ]);
});
