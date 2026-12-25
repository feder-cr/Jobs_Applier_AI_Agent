// The resume builder of the invented people. It reads, draws and checks with the same code as the server does, and
// keeps everything in memory.
import type { PersonApi, ResumeApi } from "@/contract/api";
import { ApiError } from "@/contract/errors";
import type { JobDetail, ResumeDocument, ResumeDraft, ResumeDraftInput, TailoredResume } from "@/contract/schema";
import { changesBetween } from "@/resume/changes";
import { cleanDocument, emptyDocument, fileNameFor, lengthOf, refuseTooLong } from "@/resume/document";
import { checkTailored } from "@/resume/tailored";

const DAY = 86_400_000;

/** What Ada uploaded nine days ago. */
export const ADA: ResumeDocument = {
  basics: {
    name: "Ada Rossi",
    label: "Backend Engineer",
    email: "ada.rossi@example.com",
    phone: "+49 30 23125 014",
    url: null,
    summary:
      "Backend engineer with six years in freight and port software. I like systems that people depend on at bad hours, and I write things down so that others can run them too.",
    location: { city: "Berlin", region: null, countryCode: "DE" },
    profiles: [
      { network: "LinkedIn", url: "https://linkedin.com/in/ada-rossi-example" },
      { network: "GitHub", url: "https://github.com/ada-rossi-example" },
    ],
  },
  work: [
    {
      name: "Marlin Freight",
      position: "Backend Engineer",
      location: "Berlin, Germany",
      startDate: "2023-03",
      endDate: null,
      highlights: [
        "Worked on the booking system in Python and PostgreSQL, used by 340 shippers.",
        "Kept the rates service up through three peak seasons, with one incident in December 2024.",
        "Moved nightly price imports from cron scripts to a queue, which cut late prices from 9 a week to 1.",
        "Wrote the on-call handbook that the team still uses.",
        "Looked after two interns.",
      ],
    },
    {
      name: "Tidepool Software",
      position: "Software Engineer",
      location: "Genoa, Italy",
      startDate: "2020-06",
      endDate: "2023-02",
      highlights: [
        "Built the scheduling service for small ports in Go, now running in 14 harbors.",
        "Replaced a shared spreadsheet with an API that harbor masters use from their phones.",
        "Added tests to a legacy tide model before changing it, and found two errors from 2011.",
      ],
    },
  ],
  education: [
    {
      institution: "Example University of Genoa",
      studyType: "MSc",
      area: "Computer Science",
      startDate: "2018-09",
      endDate: "2020-05",
      score: "108 / 110",
    },
  ],
  skills: [
    { name: "Languages", keywords: ["Python", "Go", "SQL", "TypeScript"] },
    { name: "Systems", keywords: ["PostgreSQL", "RabbitMQ", "Docker", "Terraform"] },
  ],
  projects: [
    {
      name: "tidetable",
      url: "https://github.com/ada-rossi-example/tidetable",
      date: "2022",
      description: "Tide predictions as a small Go library, used by two sailing clubs.",
    },
  ],
  certificates: [],
  languages: [
    { language: "Italian", fluency: "Native" },
    { language: "English", fluency: "Fluent" },
    { language: "German", fluency: "B2" },
  ],
};

/** What an AI makes of Ada's resume: other words, another order, less, and nothing new. */
export function inventedProposal(own: ResumeDocument): ResumeDocument {
  const made = structuredClone(own);
  const [marlin, tidepool] = made.work;
  made.basics.summary =
    "Backend engineer with six years in freight and port software, used to systems that people depend on at bad hours.";
  if (marlin) {
    const [booking, rates = "", imports = "", handbook = ""] = marlin.highlights;
    if (booking) {
      marlin.highlights = [
        rates.replace("Kept the rates service up", "Kept the rates service, Python on PostgreSQL, up"),
        "Worked on the booking system that 340 shippers use, in Python and PostgreSQL.",
        imports,
        handbook,
      ].filter(Boolean);
    }
  }
  if (tidepool) tidepool.highlights = tidepool.highlights.slice(0, 2);
  made.skills = made.skills.toReversed();
  return made;
}

export class FakeResumes implements ResumeApi {
  /** The file they uploaded, once there is one other than Ada's. */
  pdf: Uint8Array | null = null;
  private kept: ResumeDraft | null = null;
  private made: TailoredResume[] = [];

  constructor(
    private readonly me: Pick<PersonApi, "profile" | "putResume">,
    private readonly jobs: JobDetail[],
  ) {
    for (const [days, job] of jobs.entries()) {
      if (!job.tailoredResume) continue;
      this.made.push(this.version(job, ADA, inventedProposal(ADA), job.tailoredResume, Date.now() - days * DAY));
    }
  }

  async upload(): Promise<Uint8Array> {
    this.pdf ??= await this.render({ document: ADA, look: { template: "modern", paper: "a4", language: "en" } });
    return this.pdf;
  }
  forget() {
    this.pdf = null;
    this.kept = null;
    this.made = [];
    for (const job of this.jobs) job.tailoredResume = null;
  }

  async draft(): Promise<ResumeDraft> {
    if (this.kept) return this.kept;
    const { resume, details } = await this.me.profile();
    if (resume) return this.readUpload();
    const document = emptyDocument();
    document.basics.name = `${details.firstName} ${details.lastName}`.trim();
    document.basics.email = details.email;
    return {
      document,
      look: { template: "classic", paper: "letter", language: "en" },
      unsure: [],
      updatedAt: null,
    };
  }
  async readUpload(): Promise<ResumeDraft> {
    const { readResume } = await import("@/resume/read");
    const read = await readResume(await this.upload());
    if (!read)
      throw new ApiError(
        422,
        "resume_not_read",
        "We cannot tell the parts of this PDF apart. Type it in to edit it here.",
      );
    return { ...read, look: { template: "classic", paper: "a4", language: "en" }, updatedAt: null };
  }
  async saveDraft({ document, look, unsure = [], replaces }: ResumeDraftInput): Promise<ResumeDraft> {
    refuseTooLong(document);
    if (replaces !== undefined && replaces !== (this.kept?.updatedAt ?? null))
      throw new ApiError(
        409,
        "draft_changed",
        "Your resume was changed in another tab or app since you opened it here.",
      );
    this.kept = { document: cleanDocument(document), look, unsure, updatedAt: new Date().toISOString() };
    return this.kept;
  }
  async render({ document, look }: ResumeDraftInput): Promise<Uint8Array> {
    return (await import("@/resume/render")).renderResume(document, look);
  }
  async useDraft() {
    if (!this.kept) throw new ApiError(409, "no_draft", "There is no resume to use yet. Save it first.");
    refuseUnfinished(this.kept.document);
    return this.me.putResume({ bytes: await this.render(this.kept), fileName: fileNameFor(this.kept.document) });
  }

  async tailored() {
    return this.made.toSorted((a, b) => b.createdAt.localeCompare(a.createdAt));
  }
  async propose(listingId: string, document: ResumeDocument) {
    const own = (await this.draft()).document;
    const problems = checkTailored(own, document);
    if (problems.length > 0)
      throw new ApiError(422, "not_in_resume", "This version says things that your resume does not.", { problems });
    return this.keep(listingId, own, document, "proposed");
  }
  async approveTailored(listingId: string, document: ResumeDocument) {
    this.find(listingId);
    refuseUnfinished(document);
    return this.keep(listingId, (await this.draft()).document, document, "approved");
  }
  async deleteTailored(listingId: string) {
    this.made = this.made.filter((one) => one.listingId !== listingId);
    const job = this.jobs.find((one) => one.listingId === listingId);
    if (job) job.tailoredResume = null;
  }
  async renderTailored(listingId: string) {
    return this.render(this.find(listingId));
  }

  private find(listingId: string): TailoredResume {
    const made = this.made.find((one) => one.listingId === listingId);
    if (!made) throw new ApiError(404, "tailored_resume_not_found", "There is no resume made for this job.");
    return made;
  }
  private keep(listingId: string, own: ResumeDocument, document: ResumeDocument, state: TailoredResume["state"]) {
    const job = this.jobs.find((one) => one.listingId === listingId);
    if (!job) throw new ApiError(404, "job_not_found", "This job is not open any more.");
    const version = this.version(job, own, document, state, Date.now());
    this.made = [...this.made.filter((one) => one.listingId !== listingId), version];
    job.tailoredResume = state;
    return version;
  }
  private version(
    job: JobDetail,
    own: ResumeDocument,
    document: ResumeDocument,
    state: TailoredResume["state"],
    at: number,
  ): TailoredResume {
    return {
      listingId: job.listingId,
      jobTitle: job.title,
      company: job.company,
      state,
      document,
      look: { template: "modern", paper: "a4", language: "en" },
      changes: changesBetween(own, document),
      createdAt: new Date(at).toISOString(),
    };
  }
}

function refuseUnfinished(document: ResumeDocument) {
  if (document.basics.name.trim() && lengthOf(document) >= 200) return;
  throw new ApiError(
    422,
    "resume_unfinished",
    "This resume is not ready to send. Add your name and your work or your education first.",
  );
}
