import { expect, test } from "bun:test";
import { Document, Page, renderToBuffer, Text, View } from "@react-pdf/renderer";
import type { ReactElement, ReactNode } from "react";
import { resumeDocumentSchema } from "@/contract/schema";
import { emptyDocument, month } from "../document";
import { engineer } from "../samples";
import { readLines, readResume } from ".";

const read = async (pdf: ReactElement) =>
  (await readResume(new Uint8Array(await renderToBuffer(pdf as Parameters<typeof renderToBuffer>[0]))))?.document;

// Resumes as other people's templates draw them. The jobs are the engineer's, so that every field is known.
const jobs = engineer.work.slice(0, 3);
type Job = (typeof jobs)[number];
const dates = (job: Job, dash = " - ") =>
  `${month(job.startDate, "en")}${dash}${job.endDate ? month(job.endDate, "en") : "Present"}`;
const Between = ({ left, right }: { left: ReactNode; right: ReactNode }) => (
  <View style={{ flexDirection: "row", justifyContent: "space-between" }}>
    <Text>{left}</Text>
    <Text>{right}</Text>
  </View>
);
const Points = ({ job }: { job: Job }) =>
  job.highlights.map((text) => (
    <View key={text} style={{ flexDirection: "row" }}>
      <Text style={{ width: 10 }}>•</Text>
      <Text style={{ flex: 1 }}>{text}</Text>
    </View>
  ));

test("employer and place over title and dates, and the points in long lines", async () => {
  const document = await read(
    <Document>
      <Page size="LETTER" style={{ padding: 40, fontSize: 10.5, fontFamily: "Times-Roman" }}>
        <Text style={{ fontSize: 22, textAlign: "center" }}>Zofia Wojcik</Text>
        <Text style={{ textAlign: "center" }}>
          212-555-0143 | zofia@example.com | linkedin.com/in/example-zofia | github.com/example-zofia
        </Text>
        <Text>Education</Text>
        <Between left="Example University" right="Krakow, Poland" />
        <Between left="Bachelor of Science in Computer Science, GPA: 3.8" right="Aug. 2008 – May 2012" />
        <Text>Experience</Text>
        {jobs.map((job) => (
          <View key={job.name}>
            <Between left={job.name} right={job.location} />
            <Between left={job.position} right={dates(job, " – ")} />
            <Points job={job} />
          </View>
        ))}
        <Text>Technical Skills</Text>
        <Text>Languages: Java, Python, C/C++, SQL (Postgres), JavaScript</Text>
        <Text>Developer Tools: Git, Docker, Google Cloud Platform</Text>
      </Page>
    </Document>,
  );
  expect(document?.work).toEqual(jobs);
  expect(document?.basics).toMatchObject({
    name: "Zofia Wojcik",
    email: "zofia@example.com",
    phone: "212-555-0143",
    profiles: [
      { network: "LinkedIn", url: "https://linkedin.com/in/example-zofia" },
      { network: "GitHub", url: "https://github.com/example-zofia" },
    ],
  });
  expect(document?.education).toEqual([
    {
      institution: "Example University",
      studyType: "Bachelor of Science",
      area: "Computer Science",
      startDate: "2008-08",
      endDate: "2012-05",
      score: "3.8",
    },
  ]);
  expect(document?.skills).toEqual([
    { name: "Languages", keywords: ["Java", "Python", "C/C++", "SQL (Postgres)", "JavaScript"] },
    { name: "Developer Tools", keywords: ["Git", "Docker", "Google Cloud Platform"] },
  ]);
});

test("a sidebar is read apart from the column beside it", async () => {
  const document = await read(
    <Document>
      <Page size="A4" style={{ flexDirection: "row", fontSize: 9.5 }}>
        <View style={{ width: 170, padding: 20 }}>
          {["Contact", "zofia@example.com", "+44 20 7946 0958", "London, UK"].map((line) => (
            <Text key={line}>{line}</Text>
          ))}
          {["Skills", "Go", "PostgreSQL", "Kafka", "Languages", "English (Fluent)", "Polish (Native)"].map((line) => (
            <Text key={line}>{line}</Text>
          ))}
        </View>
        <View style={{ flex: 1, padding: 24 }}>
          <Text style={{ fontSize: 24 }}>Zofia Wojcik</Text>
          <Text style={{ fontSize: 13 }}>Senior Backend Engineer</Text>
          <Text>Work Experience</Text>
          {jobs.map((job) => (
            <View key={job.name} style={{ marginTop: 6 }}>
              <Text>{job.position}</Text>
              <Text>
                {job.name}, {job.location}
              </Text>
              <Text>{dates(job)}</Text>
              <Points job={job} />
            </View>
          ))}
          <Text>Education</Text>
          <Text>Example University of Krakow</Text>
          <Text>MSc Computer Science</Text>
          <Text>2010 - 2012</Text>
        </View>
      </Page>
    </Document>,
  );
  expect(document?.work).toEqual(jobs);
  expect(document?.basics).toMatchObject({
    name: "Zofia Wojcik",
    label: "Senior Backend Engineer",
    email: "zofia@example.com",
    phone: "+44 20 7946 0958",
    location: { city: "London", region: null, countryCode: "GB" },
  });
  expect(document?.education).toMatchObject([{ institution: "Example University of Krakow", studyType: "MSc" }]);
  expect(document?.skills).toEqual([{ name: "", keywords: ["Go", "PostgreSQL", "Kafka"] }]);
  expect(document?.languages).toEqual([
    { language: "English", fluency: "Fluent" },
    { language: "Polish", fluency: "Native" },
  ]);
});

test("LinkedIn's own PDF, with several titles at one employer", () => {
  const { document } = readLines([
    "Contact",
    "jane@example.com",
    "www.linkedin.com/in/jane-example-",
    "1a2b3c (LinkedIn)",
    "Top Skills",
    "Triage",
    "Wound Care",
    "Languages",
    "Spanish (Professional Working Proficiency)",
    "Certifications",
    "Advanced Cardiac Life Support",
    "Jane Example",
    "Charge Nurse at Lakeside Example Hospital",
    "Austin, Texas, United States",
    "Summary",
    "I keep a busy floor calm.",
    "Experience",
    "Lakeside Example Hospital",
    "3 years 2 months",
    "Charge Nurse",
    "March 2021 - Present (1 year 10 months)",
    "Austin, Texas, United States",
    "• Lead a floor of twelve nurses",
    "through nights and weekends.",
    "Page 1 of 2",
    "Staff Nurse",
    "November 2019 - February 2021 (1 year 4 months)",
    "Education",
    "Example State University",
    "Bachelor of Science - BS, Nursing · (2013 - 2017)",
  ]);
  expect(document.basics).toMatchObject({
    name: "Jane Example",
    label: "Charge Nurse at Lakeside Example Hospital",
    email: "jane@example.com",
    summary: "I keep a busy floor calm.",
    profiles: [{ network: "LinkedIn", url: "https://www.linkedin.com/in/jane-example-1a2b3c" }],
  });
  const employer = { name: "Lakeside Example Hospital" };
  expect(document.work).toMatchObject([
    {
      ...employer,
      position: "Charge Nurse",
      startDate: "2021-03",
      endDate: null,
      highlights: ["Lead a floor of twelve nurses through nights and weekends."],
    },
    { ...employer, position: "Staff Nurse", startDate: "2019-11", endDate: "2021-02" },
  ]);
  expect(document.education).toMatchObject([{ institution: "Example State University", area: "Nursing" }]);
  expect(document.skills.flatMap(({ keywords }) => keywords)).toEqual(["Triage", "Wound Care"]);
  expect(document.languages).toEqual([{ language: "Spanish", fluency: "Professional Working Proficiency" }]);
  expect(document.certificates).toMatchObject([{ name: "Advanced Cardiac Life Support" }]);
});

test("a link that wraps at a hyphen is read whole", async () => {
  const document = await read(
    <Document>
      <Page size="LETTER" style={{ padding: 40, fontSize: 10.5 }}>
        <Text style={{ fontSize: 22 }}>Zofia Wojcik</Text>
        <Text>zofia@example.com | London, UK | linkedin.com/in/example-</Text>
        <Text>zofia-wojcik | github.com/example-</Text>
        <Text>zofia</Text>
        <Text>Projects</Text>
        <Text>Ledger Tools</Text>
        <Text>https://example.com/tools/ledger-</Text>
        <Text>fmt</Text>
      </Page>
    </Document>,
  );
  expect(document?.basics.profiles.map(({ url }) => url)).toEqual([
    "https://linkedin.com/in/example-zofia-wojcik",
    "https://github.com/example-zofia",
  ]);
  expect(document?.projects).toMatchObject([{ name: "Ledger Tools", url: "https://example.com/tools/ledger-fmt" }]);
});

test("what follows a link that ends in a hyphen is not taken into it", () => {
  const { document } = readLines([
    "Jane Example",
    "linkedin.com/in/jane-example-",
    "jane@example.com",
    "github.com/jane-",
    "experience",
    "Nurse, Lakeside Example Hospital",
    "May 2021 – Present",
  ]);
  expect(document.basics.profiles.map(({ url }) => url)).toEqual([
    "https://linkedin.com/in/jane-example-",
    "https://github.com/jane-",
  ]);
  expect(document.basics.email).toBe("jane@example.com");
  expect(document.work).toHaveLength(1);
});

test("a German resume with its own headings and dates", () => {
  const { document } = readLines([
    "Lebenslauf",
    "Name: Jörg Süßmayr",
    "E-Mail: joerg@example.com",
    "Telefon: +49 30 23125 014",
    "Berufserfahrung",
    "04/2019 – heute | Einkaufsleiter",
    "Beispiel Feinkost GmbH, Köln",
    "• Führung eines Teams von sechs Einkäufern",
    "09/2013 – 03/2019 | Einkäufer",
    "Musterhof Großhandel AG, Düsseldorf",
    "Sprachen",
    "Deutsch (Muttersprache), Englisch (C1)",
  ]);
  expect(document.basics).toMatchObject({
    name: "Jörg Süßmayr",
    email: "joerg@example.com",
    phone: "+49 30 23125 014",
  });
  expect(document.work).toMatchObject([
    { name: "Beispiel Feinkost GmbH", position: "Einkaufsleiter", startDate: "2019-04", endDate: null },
    { name: "Musterhof Großhandel AG", position: "Einkäufer", startDate: "2013-09", endDate: "2019-03" },
  ]);
  expect(document.languages).toEqual([
    { language: "Deutsch", fluency: "Muttersprache" },
    { language: "Englisch", fluency: "C1" },
  ]);
});

test("names, titles, employers and schools are guesses, and what has a form of its own is not", () => {
  const { unsure } = readLines([
    "Dana Whitlock",
    "dana@example.com",
    "Experience",
    "Registered Nurse, Lakeside Example Hospital",
    "May 2021 – Present",
    "• Triage up to 40 patients a shift.",
    "Education",
    "BSc Nursing, Example State University, 2018",
  ]);
  expect(unsure).toContain("basics.name");
  expect(unsure).toContain("work.0.position");
  expect(unsure).toContain("work.0.name");
  expect(unsure).toContain("education.0.institution");
  expect(unsure.filter((path) => /email|highlights|Date/.test(path))).toEqual([]);
});

test("what is no resume is null, and nothing throws", async () => {
  const bytes = (text: string) => new TextEncoder().encode(text);
  expect(await readResume(new Uint8Array())).toBeNull();
  expect(await readResume(bytes("not a pdf"))).toBeNull();
  expect(await readResume(bytes("%PDF-1.7\n%%EOF"))).toBeNull();
  const pdf = await renderToBuffer(
    <Document>
      <Page size="A4">
        <Text>Jane Example</Text>
        <Text>jane@example.com</Text>
      </Page>
    </Document>,
  );
  expect((await readResume(new Uint8Array(pdf)))?.document.basics.email).toBe("jane@example.com");
  await readResume(pdf);
  expect(pdf.subarray(0, 5).toString()).toBe("%PDF-"); // the caller's bytes are still the caller's
  // Cut off anywhere, it is read or it is not.
  for (const part of [0.2, 0.5, 0.8, 0.98]) await readResume(new Uint8Array(pdf.subarray(0, pdf.length * part)));
  const scan = await renderToBuffer(
    <Document>
      <Page size="A4" />
    </Document>,
  );
  expect(await readResume(new Uint8Array(scan))).toBeNull();
  expect(readLines([]).document).toEqual(emptyDocument());
});

test("no text is too strange to fit the contract, and none takes long to read", () => {
  const pieces = [
    "A",
    "1 ",
    "((",
    "•",
    " | ",
    "a@a.",
    "x.y.",
    "http://a.a.",
    "Jan 2020 – ",
    "Berlin, ",
    "– ",
    "GPA 3.",
  ];
  const heads = ["Experience", "Education", "Skills", "Projects", "Certifications", "Languages", "Summary"];
  for (const piece of pieces) {
    const long = piece.repeat(1000 / piece.length);
    const many = Array.from({ length: 300 }, () => piece.repeat(5));
    const start = performance.now();
    const { document } = readLines(["Dana Whitlock", ...heads.flatMap((head) => [head, long, "x", long, ...many])]);
    expect(performance.now() - start).toBeLessThan(2500);
    expect(resumeDocumentSchema.safeParse(document).error).toBeUndefined();
  }
});
