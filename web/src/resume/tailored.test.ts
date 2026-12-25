import { expect, test } from "bun:test";
import type { ResumeDocument } from "@/contract/schema";
import { buyer, engineer, nurse } from "./samples";
import { checkTailored } from "./tailored";

/** The problems found when a copy of the resume is changed in one place. */
const change = (base: ResumeDocument, edit: (copy: ResumeDocument) => void) => {
  const copy = structuredClone(base);
  edit(copy);
  return checkTailored(base, copy);
};
type Job = ResumeDocument["work"][number];
const job = (document: ResumeDocument, at: number) => document.work[at] as Job;

/** The problems with another wording of one line. */
const reword = (base: ResumeDocument, at: number, line: number, text: string) =>
  change(base, (copy) => {
    job(copy, at).highlights[line] = text;
  }).map(({ message }) => message);

test("a resume left as it is has no problems", () => {
  for (const person of [nurse, engineer, buyer]) expect(checkTailored(person, structuredClone(person))).toEqual([]);
});

test.each([
  [
    engineer,
    0,
    0,
    "Split one billing service into four, so the median invoice run fell from 47 to 6 minutes for 1,900 customers.",
  ],
  [
    engineer,
    0,
    0,
    "Cut the median invoice run from 47 to 6 minutes (1900 customers) by leading the split of a single billing service.",
  ],
  [
    engineer,
    0,
    1,
    "Settlement workflow in Go and PostgreSQL: designed to be idempotent, it reconciled £1.2 billion of freight charges.",
  ],
  [
    engineer,
    0,
    2,
    "Moved traffic off a shared queue and rehearsed failover monthly, raising API availability to 99.95%.",
  ],
  [engineer, 0, 3, "Mentored 3 engineers, two of them promoted within 18 months."],
  [engineer, 1, 0, "Built a refund and chargeback flow in Java and Kafka for 340 merchants."],
  [
    engineer,
    1,
    1,
    "Reduced false fraud flags by 31 percent with one efficient screen of the 5 signals reviewers actually used.",
  ],
  [engineer, 2, 0, "Shipped a warehouse scanner app (C#, .NET) to sixty sites in Poland and Czechia."],
  [engineer, 2, 1, "Replaced nightly CSV imports with an event feed in NodeJS, making stock levels minutes old."],
  [engineer, 4, 1, "Wrote a one-page guide to the 5 most common support questions, which halved calls."],
  [nurse, 0, 0, "Emergency department triage of up to 40 patients per shift, 32 beds."],
  [
    nurse,
    0,
    1,
    "Rewrote the standing orders with 2 physicians, cutting the median time to first medication from 28 to 17 minutes.",
  ],
  [nurse, 0, 2, "Trained new nurses in sepsis screening, with 14 finishing the program."],
  [nurse, 1, 1, "Ran the monthly wound care workshop for the night team, with records in Epic."],
  [nurse, 1, 0, "Provided care on a surgical floor for 5 to 7 patients a shift."],
  [buyer, 0, 0, "Führung von 6 Einkäufern, Volumen 38 Millionen Euro im Jahr."],
  [buyer, 0, 1, "Frachtkosten um 11 Prozent gesenkt: Lieferungen aus Südtirol und Österreich gebündelt."],
  [buyer, 1, 1, "Preisverhandlungen mit 45 Erzeugern, jährlich."],
])("other words for the same facts are fine: %#", (person, at, line, text) => {
  expect(reword(person, at, line, text)).toEqual([]);
});

test.each([
  // a number that is new, bigger, more exact, from another job, or counts something else
  [engineer, 1, 0, "Built the refund and chargeback flow used by 400 merchants, in Java and Kafka.", "400"],
  [engineer, 1, 0, "Built the refund and chargeback flow used by 340+ merchants, in Java and Kafka.", "340+"],
  [engineer, 1, 0, "Built the refund and chargeback flow used by over 340 merchants, in Java and Kafka.", "over 340"],
  [engineer, 1, 0, "Built the refund and chargeback flow used by 1,900 merchants, in Java and Kafka.", "1,900"],
  [engineer, 1, 1, "Reduced false fraud flags by 31 points by giving reviewers the 5 signals they used.", "31"],
  [
    engineer,
    0,
    1,
    "Designed a settlement workflow in Go and PostgreSQL that has reconciled $1.2bn of freight charges.",
    "$1.2bn",
  ],
  [
    engineer,
    0,
    1,
    "Designed a settlement workflow in Go and PostgreSQL that has reconciled 1.2bn of freight charges.",
    "1.2bn",
  ],
  [engineer, 0, 3, "Mentor five engineers; two were promoted within eighteen months.", "5"],
  [engineer, 3, 2, "Set up the first automated deployment, so releases doubled from monthly to daily.", "2x"],
  [
    engineer,
    3,
    0,
    "Moved a reporting stack of hundreds of queries into a tested pipeline for the finance team.",
    "hundreds",
  ],
  [
    engineer,
    3,
    0,
    "Moved a third of a reporting stack of 212 queries into a tested pipeline for the finance team.",
    "a third",
  ],
  [nurse, 0, 0, "Triage 40 patients a shift in a 32-bed emergency department.", "40"],
  [nurse, 1, 0, "Cared for 8 patients a shift on a surgical floor.", "8"], // 2018-08 is no 8
  [buyer, 0, 1, "Senkung der Frachtkosten um 15 % durch gebündelte Lieferungen aus Südtirol und Österreich.", "15 %"],
])("a number the person did not write is refused: %#", (person, at, line, text, words) => {
  expect(reword(person, at, line, text)).toEqual([
    `“${words}” is not in what you wrote about this job. Keep every number as you wrote it.`,
  ]);
});

test.each([
  [engineer, 1, 0, "Built the refund and chargeback flow for 340 merchants in Java, Kafka and Flink.", "Flink"],
  [engineer, 1, 0, "Built the refund and chargeback flow for 340 merchants in Java and RabbitMQ.", "RabbitMQ"],
  [engineer, 1, 0, "Built the refund and chargeback flow for 340 merchants in Java and rabbitmq.", "rabbitmq"],
  [engineer, 1, 0, "Built the refund and chargeback flow for 340 merchants in Java and C++.", "C++"],
  [engineer, 1, 0, "Built the refund and chargeback flow for 340 merchants in Java on S3.", "S3"],
  [engineer, 1, 0, "Built the refund and chargeback flow for 340 merchants, Java and Kafka, for Stripe.", "Stripe"],
  [engineer, 1, 0, "Built the refund and chargeback flow for 340 merchants, see evil.example.", "evil.example"],
  [engineer, 1, 0, "Built the refund and chargeback flow for 340 merchants with machine learning.", "machine learning"],
  [engineer, 3, 3, "Added request tracing in Python and R across eleven services.", "R"],
  [nurse, 0, 0, "Triage up to 40 patients a shift in a 32-bed ICU emergency department.", "ICU"],
  [nurse, 1, 1, "Ran the monthly wound care workshop in Word for the night team.", "Word"],
  [buyer, 0, 2, "Einführung von Salesforce und SAP Ariba für 140 Lieferanten.", "Salesforce"],
])("a name the resume does not have is refused: %#", (person, at, line, text, name) => {
  expect(reword(person, at, line, text)).toEqual([`“${name}” is not in your resume.`]);
});

test("a name that begins a line is noticed too", () => {
  expect(reword(engineer, 3, 3, "Zipkin request tracing in Python across eleven services.")).toEqual([
    "“Zipkin” is not in your resume. Begin with another word.",
  ]);
  expect(reword(engineer, 3, 3, "Kubernetes request tracing in Python across eleven services.")).toEqual([]);
});

test("a plain word in the resume is no proof of the tool with the same name", () => {
  const base = structuredClone(nurse);
  job(base, 1).highlights.push("Helped the clinic go live with a swift intake process.");
  expect(reword(base, 1, 2, "Helped the clinic go live with a Swift intake process.")).toEqual([
    "“Swift” is not in your resume.",
  ]);
  const add = (keyword: string) => change(base, (copy) => copy.skills[1]?.keywords.push(keyword));
  expect(add("Go")).toEqual([{ path: "skills.1.keywords.2", message: "“Go” is not in your resume." }]);
  expect(add("Intake process")).toEqual([]);
});

test.each([
  [engineer, 1, 0, "Led the refund and chargeback flow used by 340 merchants, in Java and Kafka.", "Led"],
  [nurse, 1, 0, "Managed care for five to seven patients a shift on a surgical floor.", "Managed"],
  [nurse, 1, 1, "Ran the monthly wound care workshop for the night team, as a top performer.", "top performer"],
  [nurse, 1, 1, "Ran the award-winning monthly wound care workshop for the night team.", "award"],
  [nurse, 0, 2, "Train new certified nurses on sepsis screening; 14 have finished the program.", "certified"],
])("a bigger claim than the person made is refused: %#", (person, at, line, text, claim) => {
  expect(reword(person, at, line, text)).toEqual([`“${claim}” says more than what you wrote about this job does.`]);
});

const NO_ORIGIN = "This does not come from a line of this job. Rephrase one of its lines, each at most once.";

test("a line has to come from a line of the same job, and each gives one", () => {
  expect(reword(nurse, 1, 1, "Improved patient satisfaction and communication with families.")).toEqual([NO_ORIGIN]);
  const [first = "", second = ""] = job(nurse, 0).highlights;
  const again = change(nurse, (copy) => {
    job(copy, 0).highlights = [first, "Triage of up to 40 patients in the emergency department.", second];
  });
  expect(again).toEqual([{ path: "work.0.highlights.1", message: NO_ORIGIN }]);
  expect(reword(engineer, 1, 2, job(engineer, 3).highlights[2] ?? "")).toEqual([NO_ORIGIN]);
  expect(reword(nurse, 1, 1, "")).toEqual([NO_ORIGIN]);
});

test("lines, skills and projects may change places or be left out", () => {
  const less = change(engineer, (copy) => {
    job(copy, 0).highlights.reverse().pop();
    job(copy, 3).highlights = [];
    copy.skills.reverse().pop();
    copy.skills[0]?.keywords.reverse().pop();
    copy.projects = [];
    copy.basics.summary = null;
    copy.basics.label = null;
  });
  expect(less).toEqual([]);
});

test("every fact stays, and the problem names its place and what belongs there", () => {
  const problems = change(engineer, (copy) => {
    job(copy, 0).name = "Northmoor Freight Group";
    job(copy, 1).position = "Senior Backend Engineer";
    job(copy, 2).startDate = "2016-07";
    job(copy, 2).location = null;
    job(copy, 0).endDate = "2025-01";
    copy.education[1] = { ...copy.education[1], score: "5.0" } as ResumeDocument["education"][number];
    copy.education[0] = { ...copy.education[0], studyType: "PhD" } as ResumeDocument["education"][number];
    copy.certificates[0] = { name: "AWS Certified Developer", issuer: "Amazon Web Services", date: "2024-05" };
    copy.languages[2] = { language: "German", fluency: "C2" };
    copy.basics.email = "someone.else@example.com";
    copy.basics.location.city = "Berlin";
    copy.basics.profiles[1] = { network: "GitHub", url: "https://github.com/someone-else" };
    copy.projects[0] = { ...copy.projects[0], url: "https://evil.example" } as ResumeDocument["projects"][number];
  });
  expect(Object.fromEntries(problems.map(({ path, message }) => [path, message]))).toEqual({
    "work.0.name": "This has to stay “Northmoor Freight Ltd”.",
    "work.0.endDate": "Your resume says nothing here. Leave it empty.",
    "work.1.position": "This has to stay “Backend Engineer”.",
    "work.2.startDate": "This has to stay “2017-07”.",
    "work.2.location": "This has to stay “Kraków, Poland”.",
    "education.0.studyType": "This has to stay “MSc”.",
    "education.1.score": "Your resume says nothing here. Leave it empty.",
    "certificates.0.name": "This has to stay “AWS Certified Solutions Architect, Professional”.",
    "languages.2.fluency": "This has to stay “B2”.",
    "basics.email": "This has to stay “zofia.wojcik@example.com”.",
    "basics.location.city": "This has to stay “London”.",
    "basics.profiles.1.url": "This has to stay “https://github.com/example-zofia”.",
    "projects.0.url": "This has to stay “https://github.com/example-zofia/ledgerfmt”.",
  });
});

test("nothing is added to a list of facts, taken from it or put in another order", () => {
  const paths = (edit: (copy: ResumeDocument) => void) => change(engineer, edit).map(({ path }) => path);
  expect(paths((copy) => copy.work.push(job(nurse, 0)))).toEqual(["work"]);
  expect(paths((copy) => copy.work.pop())).toEqual(["work"]);
  expect(paths((copy) => copy.education.pop())).toEqual(["education"]);
  expect(paths((copy) => copy.certificates.push({ name: "CKA", issuer: null, date: null }))).toEqual(["certificates"]);
  expect(paths((copy) => copy.languages.push({ language: "French", fluency: null }))).toEqual(["languages"]);
  expect(paths((copy) => copy.basics.profiles.push({ network: "X", url: "x.example" }))).toEqual(["basics.profiles"]);
  expect(paths((copy) => copy.projects.push({ name: "raft", url: null, date: null, description: null }))).toEqual([
    "projects.1",
  ]);
  expect(paths((copy) => copy.work.reverse())).toContain("work.0.name");
});

test("a skill has to be in the resume, in the list or in a sentence, however it is written", () => {
  const skills = (...keywords: string[]) =>
    change(engineer, (copy) => {
      copy.skills = [{ name: "Systems", keywords }];
    }).map(({ message }) => message);
  expect(skills("kafka", "Postgresql", "Node.js", "NodeJS", ".NET", "Request tracing", "CSV", "GO")).toEqual([]);
  expect(skills("Postgres", "Rust", "Azure", "Request")).toEqual([
    "“Postgres” is not in your resume.",
    "“Rust” is not in your resume.",
    "“Azure” is not in your resume.",
  ]);
  expect(skills("Java and Kafka expert", "C++", "C")).toHaveLength(3);
  expect(change(engineer, (copy) => copy.skills.push({ name: "Cloud", keywords: [] }))).toEqual([
    { path: "skills.3.name", message: "“Cloud” is not one of the groups of skills in your resume." },
  ]);
});

test("the headline is one the person has had", () => {
  const label = (text: string) =>
    change(engineer, (copy) => {
      copy.basics.label = text;
    });
  expect(label("Backend Engineer")).toEqual([]);
  expect(label("Staff Engineer").map(({ path }) => path)).toEqual(["basics.label"]);
});

test("the summary may be new, when what it says is not", () => {
  const summary = (text: string) =>
    change(engineer, (copy) => {
      copy.basics.summary = text;
    }).map(({ message }) => message);
  expect(
    summary("Backend engineer with 9 years in payments and logistics, working in Go, Java and PostgreSQL."),
  ).toEqual([]);
  expect(summary("Backend engineer who reconciled £1.2bn of freight charges and mentored three engineers.")).toEqual(
    [],
  );
  expect(summary("Backend engineer with 10 years in payments and logistics.")).toEqual([
    "“10” is not in your resume. Keep every number as you wrote it.",
  ]);
  expect(summary("Backend engineer in payments and logistics, expert in Scala and Go.")).toEqual([
    "“Scala” is not in your resume.",
    "“expert” says more than your resume does.",
  ]);
  expect(summary("A dynamic team player seeking exciting opportunities to grow in a startup.")).toEqual([
    "Most of this summary is not in your resume. Use what the resume says.",
  ]);
});

test("a project keeps its facts and may be told in other words", () => {
  const describe = (text: string) =>
    change(engineer, (copy) => {
      if (copy.projects[0]) copy.projects[0].description = text;
    }).map(({ path, message }) => `${path}: ${message}`);
  expect(describe("Formatter for plain-text accounting files, open source, 1.4k stars.")).toEqual([]);
  expect(describe("Formatter for plain-text accounting files, open source, 14,000 stars.")).toEqual([
    "projects.0.description: “14,000” is not in what you wrote about it. Keep every number as you wrote it.",
  ]);
  expect(describe("Runs the settlement of a bank.")).toHaveLength(1);
});

test("no way of writing hides a number or a name", () => {
  const merchants = (count: string) =>
    reword(engineer, 1, 0, `Built the refund and chargeback flow for ${count} merchants.`);
  expect(merchants("３４０")).toEqual([]);
  expect(merchants("９００")).toEqual([
    "“900” is not in what you wrote about this job. Keep every number as you wrote it.",
  ]);
  expect(merchants("340 ＂small＂ ＼")).toEqual([]);
  expect(merchants("٩٠٠")).toEqual(["“٩٠٠” is not in your resume."]);

  expect(reword(engineer, 1, 0, "Built the refund and chargeback flow for 3\u200b400 merchants, in Java.")).toEqual([
    "“3400” is not in what you wrote about this job. Keep every number as you wrote it.",
  ]);
  expect(reword(engineer, 1, 0, "Built the refund and chargeback flow for 340 merchants, in Fl\u00adink.")).toEqual([
    "“Flink” is not in your resume.",
  ]);
});
