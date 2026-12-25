import type { JobDetail, Profile, ReviewField } from "@/contract/schema";

type Loose = Partial<ReviewField> & Pick<ReviewField, "fieldId" | "label" | "kind">;

function field(loose: Loose): ReviewField {
  return {
    section: null,
    value: null,
    shown: null,
    options: null,
    required: true,
    editable: true,
    needsAnswer: false,
    fileName: null,
    removable: false,
    links: [],
    draft: null,
    ...loose,
  };
}

const options = (...labels: string[]) => labels.map((label, index) => ({ label, value: String(index + 1) }));
const YES_NO = [
  { label: "Yes", value: "1" },
  { label: "No", value: "0" },
];
const COUNTRIES = options(
  "Austria",
  "Belgium",
  "Czechia",
  "Denmark",
  "Estonia",
  "Finland",
  "France",
  "Germany",
  "Ireland",
  "Italy",
  "Netherlands",
  "Norway",
  "Poland",
  "Portugal",
  "Spain",
  "Sweden",
  "Switzerland",
  "United Kingdom",
);

export interface FormOptions {
  /** Which of the three forms: a long one with sections, a short one, or one with consent boxes and lists. */
  shape: number;
  drafts?: boolean;
  /** The company added a question while the person was reading. */
  changed?: boolean;
  complete?: boolean;
}

export function inventedForm(job: JobDetail, profile: Profile, { shape, drafts, changed, complete }: FormOptions) {
  const { details, resume } = profile;
  const city = "Berlin";
  const you: ReviewField[] = [
    field({
      fieldId: "first_name",
      section: "Your details",
      label: "First name",
      kind: "text",
      value: details.firstName,
    }),
    field({ fieldId: "last_name", section: "Your details", label: "Last name", kind: "text", value: details.lastName }),
    field({
      fieldId: "email",
      section: "Your details",
      label: "Email",
      kind: "email",
      value: profile.mail.address ?? details.email,
      editable: false,
    }),
    field({ fieldId: "phone", section: "Your details", label: "Phone", kind: "phone", value: details.phone }),
  ];
  const files: ReviewField[] = [
    field({
      fieldId: "resume",
      section: "Resume and letter",
      label: "Resume",
      kind: "file",
      fileName: job.tailoredResume === "approved" ? "Ada-Rossi-Halcyon-Labs.pdf" : (resume?.fileName ?? "resume.pdf"),
      editable: false,
    }),
  ];
  const why = field({
    fieldId: "q_why",
    section: "Questions from the company",
    label: `Why do you want to work at ${job.company}?`,
    kind: "textarea",
    needsAnswer: !complete,
    value: complete
      ? "I have spent six years on software for freight, and I want to stay close to things that move."
      : null,
    draft: drafts
      ? {
          value:
            "Your team keeps a physical system running with software, which is what I did at Marlin Freight for three years. I would like to do that again, on a problem where being an hour late costs someone money.",
          basis: "Your work at Marlin Freight, and the first paragraph of the job",
        }
      : null,
  });
  const permit = [
    field({
      fieldId: "q_permit",
      section: "Questions from the company",
      label: "Are you legally authorized to work in Germany?",
      kind: "radio",
      value: "1",
      shown: "Yes",
      options: YES_NO,
    }),
    field({
      fieldId: "q_sponsor",
      section: "Questions from the company",
      label: "Will you now or in the future need sponsorship for a work permit?",
      kind: "radio",
      value: "0",
      shown: "No",
      options: YES_NO,
    }),
  ];
  const notice = field({
    fieldId: "q_notice",
    section: "Questions from the company",
    label: "What is your notice period?",
    kind: "single_select",
    needsAnswer: !complete,
    value: complete ? "2" : null,
    shown: complete ? "One month" : null,
    options: options("I can start now", "One month", "Two months", "Three months", "More than three months"),
    draft: null,
  });
  const extra = changed
    ? [
        field({
          fieldId: "q_oncall",
          section: "Questions from the company",
          label: "This role is on call one week in six. Does that work for you?",
          kind: "boolean",
          needsAnswer: true,
        }),
      ]
    : [];

  if (shape === 1) {
    return [
      ...you,
      ...files,
      field({
        fieldId: "linkedin",
        section: "Links",
        label: "LinkedIn profile",
        kind: "url",
        value: details.linkedin,
        required: false,
      }),
      ...permit,
      ...extra,
      notice,
    ];
  }
  if (shape === 2) {
    return [
      ...you,
      field({
        fieldId: "country",
        section: "Your details",
        label: "Country you live in",
        kind: "single_select",
        value: "8",
        shown: "Germany",
        options: COUNTRIES,
      }),
      ...files,
      field({
        fieldId: "letter",
        section: "Resume and letter",
        label: "Cover letter",
        kind: "cover_letter",
        fileName: "Ada-Rossi-letter.pdf",
        required: false,
        editable: false,
        removable: true,
      }),
      field({
        fieldId: "q_langs",
        section: "Questions from the company",
        label: "Which of these have you used at work?",
        kind: "multi_select",
        value: ["1", "2", "5"],
        shown: "Python, Go, PostgreSQL",
        options: options("Python", "Go", "Rust", "Java", "PostgreSQL", "MySQL", "Kafka", "Kubernetes", "Terraform"),
        required: false,
      }),
      ...permit,
      ...extra,
      field({
        fieldId: "q_databases",
        section: "Questions from the company",
        label: "Which databases have you run in production?",
        kind: "text",
        needsAnswer: !complete,
        value: complete ? "PostgreSQL" : null,
        draft: drafts
          ? {
              value: "PostgreSQL",
              basis: "Your resume says: “Rates and booking services in Python and PostgreSQL”",
            }
          : null,
      }),
      field({
        fieldId: "q_start",
        section: "Questions from the company",
        label: "When could you start?",
        kind: "date",
        needsAnswer: !complete,
        value: complete ? "2027-02-01" : null,
      }),
      field({
        fieldId: "q_salary",
        section: "Questions from the company",
        label: "What salary are you looking for, in euros a year?",
        kind: "text",
        needsAnswer: !complete,
        value: complete ? "88000" : null,
      }),
      field({
        fieldId: "privacy",
        section: "Before you send",
        label: "I have read the privacy notice for applicants.",
        kind: "checkbox",
        value: true,
        links: [{ label: "Privacy notice for applicants", url: `https://careers.example.com/privacy` }],
      }),
      field({
        fieldId: "pool",
        section: "Before you send",
        label: "Keep my application for other jobs for 12 months.",
        kind: "checkbox",
        value: false,
        required: false,
      }),
    ];
  }
  return [
    ...you,
    field({
      fieldId: "city",
      section: "Your details",
      label: "City",
      kind: "typeahead",
      value: details.city ?? city,
      required: false,
    }),
    ...files,
    field({
      fieldId: "linkedin",
      section: "Links",
      label: "LinkedIn profile",
      kind: "url",
      value: details.linkedin,
      required: false,
    }),
    field({
      fieldId: "github",
      section: "Links",
      label: "GitHub",
      kind: "url",
      value: details.github,
      required: false,
    }),
    field({
      fieldId: "work_1",
      section: "Experience",
      label: "Marlin Freight",
      kind: "display",
      value: "Backend Engineer, March 2023 to today. Rates and booking services in Python and PostgreSQL.",
      editable: false,
    }),
    field({
      fieldId: "work_2",
      section: "Experience",
      label: "Tidepool Software",
      kind: "display",
      value: "Software Engineer, June 2020 to February 2023. Scheduling for small ports, in Go.",
      editable: false,
    }),
    ...permit,
    ...extra,
    why,
    notice,
    field({
      fieldId: "q_heard",
      section: "Questions from the company",
      label: "How did you hear about this job?",
      kind: "single_select",
      value: "3",
      shown: "A job board",
      options: options("A friend", "Someone at the company", "A job board", "Social media", "An event"),
      required: false,
    }),
  ];
}
