import { expect, test } from "bun:test";
import { resumeDocumentSchema } from "@/contract/schema";
import { emptyDocument, texts } from "@/resume/document";
import { engineer, nurse } from "@/resume/samples";
import {
  added,
  type Editing,
  linkOf,
  MOST_POINTS,
  moved,
  pastedAt,
  placesOf,
  placeWords,
  pointsIn,
  removed,
  SECTIONS,
  skillsIn,
  tidied,
  valueAt,
  written,
} from "./resume-form";

const editing = (more: Partial<Editing> = {}): Editing => ({ document: nurse, unsure: [], open: [], ...more });

test("the form reaches every value a resume can have", () => {
  const reached = new Set(
    SECTIONS.flatMap(({ list, blank, lines }) => {
      const names = [...lines.map(({ name }) => name), "highlights", "keywords"];
      return Object.keys(blank).flatMap((name) => (names.includes(name) ? [`${list}.${name}`] : []));
    }),
  );
  const { basics: _, ...lists } = resumeDocumentSchema.shape;
  const all = Object.entries(lists).flatMap(([list, schema]) =>
    Object.keys(schema.element.shape).map((name) => `${list}.${name}`),
  );
  expect([...reached].sort()).toEqual(all.sort());
  for (const { list, blank, max } of SECTIONS) {
    const full = (count: number) => ({ ...emptyDocument(), [list]: Array(count).fill(blank) });
    expect(resumeDocumentSchema.safeParse(full(max)).success).toBe(true);
    expect(resumeDocumentSchema.safeParse(full(max + 1)).success).toBe(false);
  }
});

test("what a person writes is no longer a guess, and the document before is left alone", () => {
  const before = editing({ unsure: ["work.0.position", "work.0.name"] });
  const after = written(before, "work.0.position", "Charge Nurse");
  expect(valueAt(after.document, "work.0.position")).toBe("Charge Nurse");
  expect(after.unsure).toEqual(["work.0.name"]);
  expect(nurse.work[0]?.position).toBe("Registered Nurse, Emergency");
});

test("marks and open entries go where their entry goes, and leave with it", () => {
  const before = editing({ unsure: ["basics.name", "work.0.name", "work.1.position"], open: ["work.1", "skills.0"] });
  const down = moved(before, "work", 0, 1);
  expect(down.document.work.map(({ name }) => name)).toEqual(["Hillcrest Example Clinic", "Lakeside Example Hospital"]);
  expect(down.unsure).toEqual(["basics.name", "work.1.name", "work.0.position"]);
  expect(down.open).toEqual(["work.0", "skills.0"]);
  expect(moved(before, "work", 0, -1)).toBe(before);
  expect(moved(before, "work", 1, 1)).toBe(before);
  const less = removed(before, "work", 0);
  expect(less.document.work).toEqual(nurse.work.slice(1));
  expect(less.unsure).toEqual(["basics.name", "work.0.position"]);
  expect(less.open).toEqual(["work.0", "skills.0"]);
});

test("ten entries and more keep their own marks", () => {
  const document = { ...nurse, work: Array(12).fill(nurse.work[0]) };
  expect(removed(editing({ document, unsure: ["work.1.name", "work.11.name"] }), "work", 1).unsure).toEqual([
    "work.10.name",
  ]);
});

test("what is begun and empty is neither saved nor printed, and marks still point to their entry", () => {
  let now = added(editing(), "work", SECTIONS[0]?.blank);
  expect(now.open).toEqual(["work.2"]);
  now = { ...moved(moved(now, "work", 2, -1), "work", 1, -1), unsure: ["work.1.name"] };
  now = written(now, "work.1.highlights", ["", ...(nurse.work[0]?.highlights ?? []), "  "]);
  now = added(now, "basics.profiles", linkOf(""));
  const tidy = tidied(now);
  expect(tidy.document).toEqual(nurse);
  expect(tidy.unsure).toEqual(["work.0.name"]);
});

test("a paste becomes points, and typing is left as it is typed", () => {
  expect(pointsIn("Ran the ward ")).toEqual(["Ran the ward "]);
  expect(pointsIn("• Ran the ward\n\n- Trained two nurses\n  3 nights a week")).toEqual([
    "Ran the ward",
    "Trained two nurses",
    "3 nights a week",
  ]);
  expect(pointsIn("\n")).toEqual([""]);
});

test("pasted lines go where the cursor is, whole, and never push out a point that was there", () => {
  const long = "Ran the ward ".repeat(60).trim();
  expect(pastedAt(["Led nights", "Trained nurses"], 0, [4, 10], `• ${long}\n• ${long}`)).toEqual({
    points: [`Led ${long}`, long, "Trained nurses"],
    last: 1,
    left: 0,
  });
  const full = Array.from({ length: MOST_POINTS - 1 }, (_, at) => `Point ${at}`);
  const { points, last, left } = pastedAt(full, 0, [5, 5], "a\nb\nc\nd");
  expect(points).toEqual(["Pointa", "b 0", ...full.slice(1)]);
  expect([points.length, last, left]).toEqual([MOST_POINTS, 1, 2]);
  expect(pastedAt([...full, "Last"], 0, [7, 7], "x\ny").points.at(-1)).toBe("Last");
});

test("skills are split at commas, except inside brackets", () => {
  expect(skillsIn("Go, C, R (tidy, base),, SQL\nPython; ")).toEqual(["Go", "C", "R (tidy, base)", "SQL", "Python"]);
  // A sentence instead of a list is cut to what the contract takes, or nothing at all could be saved.
  const said = { ...engineer, skills: [{ name: "", keywords: skillsIn("word ".repeat(200)) }] };
  expect(resumeDocumentSchema.safeParse(said).success).toBe(true);
  for (const { keywords } of engineer.skills) expect(skillsIn(keywords.join(", "))).toEqual(keywords);
});

test("a link knows its network by its address", () => {
  expect(linkOf("linkedin.com/in/example-dana").network).toBe("LinkedIn");
  expect(linkOf("https://github.com/example-dana").network).toBe("GitHub");
  expect(linkOf("https://example.com").network).toBe("");
});

test("every place of a resume has a name a person knows", () => {
  for (const [path] of texts(engineer)) expect([path, placeWords(engineer, path)]).not.toEqual([path, ""]);
  expect(placeWords(nurse, "work.1.highlights.0")).toBe("Experience, Staff Nurse at Hillcrest Example Clinic");
  expect(placeWords(nurse, "basics.location.city")).toBe("Contact");
  expect(placeWords(nurse, "skills")).toBe("Skills");
  expect(placesOf(nurse, ["é"])).toEqual([]);
  expect(placesOf(nurse, ["$", "%", "3"])).toContain("work.0.highlights.0");
});
