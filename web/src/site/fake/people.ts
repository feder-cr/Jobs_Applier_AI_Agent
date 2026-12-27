import type { MessageDetail, Profile } from "@/contract/schema";
import { EMPTY_SEARCH } from "@/server/details";

const DAY = 86_400_000;
/** Where companies write to, from the first application on. */
export const ADDRESS = "ada.rossi@inbox.example.com";

export function emptyProfile(email: string): Profile {
  return {
    details: {
      firstName: "",
      lastName: "",
      email,
      phone: "",
      country: "US",
      postalCode: "",
      city: null,
      state: null,
      linkedin: null,
      github: null,
      website: null,
      workAuthorizations: [],
    },
    resume: null,
    search: { ...EMPTY_SEARCH, postedWithinDays: 30 },
    mail: { address: null },
    ready: { resume: false, details: false, missing: ["resume", "details"] },
  };
}

export function adaRossi(email: string, now: number): Profile {
  return {
    details: {
      firstName: "Ada",
      lastName: "Rossi",
      email,
      phone: "+49 30 23125 014",
      country: "DE",
      postalCode: "10999",
      city: "Berlin",
      state: null,
      linkedin: "https://www.linkedin.com/in/ada-rossi-example",
      github: "https://github.com/ada-rossi-example",
      website: null,
      workAuthorizations: [{ country: "DE", authorized: true, needsSponsorship: false }],
    },
    resume: { fileName: "Ada-Rossi.pdf", bytes: 81_234, uploadedAt: new Date(now - 9 * DAY).toISOString() },
    search: {
      ...EMPTY_SEARCH,
      titles: ["Backend Engineer", "Platform Engineer"],
      places: ["Berlin", "Amsterdam"],
      remote: true,
      exclude: ["junior"],
      postedWithinDays: 14,
    },
    mail: { address: ADDRESS },
    ready: { resume: true, details: true, missing: [] },
  };
}

/** What the upload finds in Ada's resume. */
export const SUGGESTIONS = {
  firstName: "Ada",
  lastName: "Rossi",
  phone: "+49 30 23125 014",
  linkedin: "https://www.linkedin.com/in/ada-rossi-example",
  github: "https://github.com/ada-rossi-example",
  titles: ["Backend Engineer", "Software Engineer"],
};

export function adasMail(now: number): MessageDetail[] {
  const to = ADDRESS;
  const at = (hours: number) => new Date(now - hours * 3_600_000).toISOString();
  return [
    {
      messageId: "msg_1",
      from: "talent@careers.kestrel.example",
      fromName: "Kestrel",
      subject: "A first call about Go Engineer",
      preview: "Hello Ada, thank you for applying. We would like to talk for 30 minutes about",
      receivedAt: at(1.4),
      isCode: false,
      to,
      text: "Hello Ada,\n\nThank you for applying. We would like to talk for 30 minutes about what you built at Marlin Freight, and about what the job is like day to day.\n\nPick a time that suits you: https://careers.kestrel.example/book/ada-rossi\n\nIf none of them works, answer with two that do.\n\nInes Okafor\nEngineering, Kestrel",
    },
    {
      messageId: "msg_2",
      from: "no-reply@careers.oakline.example",
      fromName: "Oakline Careers",
      subject: "Your code is 402 118",
      preview: "Use this code to confirm your email address. It works for 10 minutes.",
      receivedAt: at(5),
      isCode: true,
      to,
      text: "Use this code to confirm your email address:\n\n402 118\n\nIt works for 10 minutes. If you did not ask for it, you can ignore this email.",
    },
    {
      messageId: "msg_3",
      from: "jobs@careers.juniper9.example",
      fromName: "Juniper9",
      subject: "We have your application",
      preview: "Dear Ada Rossi, this confirms that your application for Python Engineer has arrived.",
      receivedAt: at(27),
      isCode: false,
      to,
      text: "Dear Ada Rossi,\n\nThis confirms that your application for Python Engineer has arrived. A person reads every application here. You hear from us within ten working days.\n\nJuniper9",
    },
    {
      messageId: "msg_4",
      from: "people@careers.vireo.example",
      fromName: "Vireo",
      subject: "Backend Engineer, Data Products",
      preview: "Hello Ada, we have read your application with interest and have decided to go on with",
      receivedAt: at(74),
      isCode: false,
      to,
      text: "Hello Ada,\n\nWe have read your application with interest and have decided to go on with other people for this job. It was close. A second position on the same team opens in spring, and we would be glad to see you apply again.\n\nTomas Lind\nVireo",
    },
    {
      messageId: "msg_5",
      from: "jobs@careers.kestrel.example",
      fromName: null,
      subject: null,
      preview: "Your application has been received.",
      receivedAt: at(120),
      isCode: false,
      to,
      text: "Your application has been received.",
    },
  ];
}
