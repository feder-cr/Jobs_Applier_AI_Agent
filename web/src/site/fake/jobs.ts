// Sixty jobs that do not exist, at companies that do not exist.
import type { JobDetail, Score } from "@/contract/schema";

const COMPANIES: Record<string, string> = {
  Northwind:
    "Northwind plans freight for shippers who still book trucks over the phone. 140 people, most of them in Berlin.",
  "Halcyon Labs": "Halcyon Labs makes the software that wind farms use to decide when to turn a turbine off.",
  Larkfield: "Larkfield runs the booking system behind 900 independent campsites.",
  Meridian: "Meridian reconciles payments between banks that do not trust each other's spreadsheets.",
  Tessera: "Tessera builds floor plans from laser scans, for people who renovate old buildings.",
  Oakline: "Oakline is a pharmacy that delivers, and the warehouse software that makes it possible.",
  Brightwater: "Brightwater measures water quality for 60 cities and publishes every reading.",
  Fennel: "Fennel sells recipe boxes in four countries and throws away less than 1% of what it buys.",
  "Pell & Marlow": "Pell & Marlow handles claims for small insurers. The rule here is an answer in one day.",
  Kestrel: "Kestrel makes flight planning software for gliders, drones and other slow things in the air.",
  "Ostrava Works": "Ostrava Works runs a marketplace for used machine tools.",
  Juniper9: "Juniper9 hosts databases for hospitals, inside the hospital.",
  Saltmarsh: "Saltmarsh teaches coastal towns where the next flood will go, with maps they can read.",
  Vireo: "Vireo turns birdsong recorded in forests into counts a biologist can use.",
  Copperline: "Copperline installs heat pumps and writes the software its fitters carry.",
  "Quill and Post": "Quill and Post prints and mails letters for companies that have to send them.",
};

const WORK: Record<string, { about: string; does: string[]; asks: string[] }> = {
  engineer: {
    about: "You will join a team of six that owns its services from the first sketch to the pager. We ship most days.",
    does: [
      "Build and run the services our customers wait on, mostly in Python and Go",
      "Take a problem from a conversation with support to a change in production",
      "Keep the database fast as it grows, and say so early when it will not be",
      "Review code the way you would like yours reviewed",
    ],
    asks: [
      "A few years of building systems that other people depend on",
      "Real experience with PostgreSQL, beyond writing queries",
      "Clear writing. We decide more in documents than in meetings",
    ],
  },
  data: {
    about: "Numbers here are used the same day they are made, so they have to be right and easy to find.",
    does: [
      "Model our data so that two people asking the same question get the same answer",
      "Own the pipelines, and the message people read when one is late",
      "Sit with the teams who use the numbers and find out what they do with them",
    ],
    asks: [
      "SQL you would show to a colleague",
      "Python for the parts SQL should not do",
      "Patience with messy sources",
    ],
  },
  product: {
    about:
      "You will look after one part of the product with a designer and four engineers, and talk to customers weekly.",
    does: [
      "Decide what is worth building next, and write down why",
      "Watch people use what we shipped, and change it when it does not work",
      "Say no to good ideas so that the best ones get finished",
    ],
    asks: [
      "You have shipped something people paid for",
      "You can read a query and a contract",
      "You write short documents",
    ],
  },
  design: {
    about: "Our customers work in the product for hours a day. The job is to make those hours shorter.",
    does: [
      "Design whole flows, from the empty screen to the error nobody planned for",
      "Prototype in the browser when a picture is not enough",
      "Look after our component library with two engineers",
    ],
    asks: ["A portfolio with one hard problem in it", "Comfort with dense, working software", "Good taste in words"],
  },
  operations: {
    about: "This team keeps the promises the rest of the company makes.",
    does: [
      "Run the daily work, and leave it simpler than you found it",
      "Talk to customers and suppliers when something goes wrong",
      "Write down how things are done, so that they can be done without you",
    ],
    asks: [
      "You are calm when three things are late",
      "You are good with spreadsheets",
      "You speak with customers easily",
    ],
  },
};

/** Drawings of nothing real. The companies without one show with their letters, as many do. */
const LOGOS: Record<string, string> = {
  Northwind: `<path fill="#1f4e8c" d="M8 8h32v32H8z"/><path fill="none" stroke="#fff" stroke-width="4" d="M15 33V15l18 18V15"/>`,
  "Halcyon Labs": `<path fill="#0f8f8c" d="M24 24C24 12 32 6 40 6c0 10-6 18-16 18Zm0 0C12 24 6 32 6 40c10 0 18-6 18-16Z"/>`,
  Meridian: `<circle cx="24" cy="24" r="17" fill="none" stroke="#221f5b" stroke-width="4"/><path fill="none" stroke="#221f5b" stroke-width="4" d="M24 7c-9 10-9 24 0 34 9-10 9-24 0-34Z"/>`,
  Tessera: `<path fill="#e4572e" d="M6 6h16v16H6z"/><path fill="#f3a712" d="M26 6h16v16H26z"/><path fill="#669bbc" d="M6 26h16v16H6z"/><path fill="#29335c" d="M26 26h16v16H26z"/>`,
  Oakline: `<path fill="#2f6b3c" d="M24 5a13 13 0 0 1 12 18 10 10 0 0 1-9 14v6h-6v-6a10 10 0 0 1-9-14A13 13 0 0 1 24 5Z"/>`,
  Brightwater: `<path fill="#1b7fd6" d="M24 4c8 11 13 17 13 25a13 13 0 0 1-26 0C11 21 16 15 24 4Z"/>`,
  Fennel: `<path fill="none" stroke="#5a8f29" stroke-width="4" stroke-linecap="round" d="M24 43V20M24 26 11 13M24 26l13-13M24 20V5"/>`,
  Kestrel: `<path fill="#c2410c" d="M4 14c12 0 17 3 20 9 3-6 8-9 20-9-4 10-10 15-17 15l-3 9-3-9c-7 0-13-5-17-15Z"/>`,
  Copperline: `<path fill="none" stroke="#b45f2a" stroke-width="5" d="M37 13a16 16 0 1 0 0 22"/>`,
  Vireo: `<path fill="#111" d="M6 10h10l8 20 8-20h10L28 41h-8z"/>`,
};
const logoOf = (company: string) => {
  const drawn = LOGOS[company];
  const whole = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48">${drawn}</svg>`;
  return drawn ? `data:image/svg+xml,${encodeURIComponent(whole)}` : null;
};

type Row = [
  title: string,
  company: string,
  place: string,
  workplace: "remote" | "hybrid" | "onsite" | null,
  salary: string | null,
  hoursAgo: number,
  score?: Score,
];

const ROWS: Row[] = [
  [
    "Backend Engineer",
    "Northwind",
    "Berlin, Germany",
    "hybrid",
    "€75k to €95k a year",
    3,
    s(5, "Six years of Python and PostgreSQL in logistics is close to what this team describes."),
  ],
  [
    "Senior Backend Engineer",
    "Halcyon Labs",
    "Berlin, Germany",
    "hybrid",
    "€85k to €105k a year",
    7,
    s(5, "Owns services end to end in Go and Python, as you did at your last two jobs."),
  ],
  [
    "Platform Engineer",
    "Meridian",
    "Amsterdam, Netherlands",
    "hybrid",
    "€80k to €100k a year",
    9,
    s(4, "Strong on databases and on-call. Asks for Kubernetes, which your resume names once."),
  ],
  [
    "Backend Engineer, Payments",
    "Meridian",
    "Remote, Europe",
    "remote",
    "€78k to €98k a year",
    12,
    s(4, "Payments are new to you, the rest matches."),
  ],
  [
    "Software Engineer, Backend",
    "Tessera",
    "Berlin, Germany",
    "onsite",
    "€70k to €88k a year",
    20,
    s(4, "Same stack. On site five days a week."),
  ],
  [
    "Backend Engineer",
    "Oakline",
    "Hamburg, Germany",
    "hybrid",
    "€68k to €84k a year",
    26,
    s(4, "Warehouse software, close to your work at Marlin Freight."),
  ],
  [
    "Platform Engineer",
    "Brightwater",
    "Remote, Germany",
    "remote",
    "€76k to €92k a year",
    28,
    s(3, "Half of the role is infrastructure, which you have done for one year."),
  ],
  [
    "Backend Engineer, Search",
    "Larkfield",
    "Amsterdam, Netherlands",
    "hybrid",
    "€72k to €90k a year",
    31,
    s(3, "Asks for search experience your resume does not show."),
  ],
  [
    "Backend Engineer",
    "Fennel",
    "Berlin, Germany",
    "hybrid",
    "€70k to €86k a year",
    34,
    s(3, "Good match on Python. They want German at a working level."),
  ],
  [
    "Python Engineer",
    "Juniper9",
    "Remote, Europe",
    "remote",
    null,
    44,
    s(4, "Databases inside hospitals: your PostgreSQL work is what they ask for first."),
  ],
  [
    "Site Reliability Engineer",
    "Kestrel",
    "Berlin, Germany",
    "hybrid",
    "€80k to €98k a year",
    50,
    s(2, "Mostly operations. You have built more than you have run."),
  ],
  ["Backend Engineer", "Copperline", "Rotterdam, Netherlands", "onsite", "€65k to €80k a year", 53],
  ["Senior Platform Engineer", "Saltmarsh", "Remote, Europe", "remote", "€88k to €108k a year", 60],
  ["Backend Engineer, Data Products", "Vireo", "Remote", "remote", "€74k to €92k a year", 71],
  ["Software Engineer", "Pell & Marlow", "London, United Kingdom", "hybrid", "£70k to £88k a year", 74],
  ["Backend Engineer", "Ostrava Works", "Prague, Czechia", "hybrid", null, 80],
  ["Platform Engineer, Databases", "Juniper9", "Munich, Germany", "onsite", "€82k to €100k a year", 90],
  ["Senior Backend Engineer", "Quill and Post", "Berlin, Germany", "hybrid", "€84k to €99k a year", 96],
  ["Backend Engineer, Integrations", "Northwind", "Berlin, Germany", "hybrid", "€72k to €90k a year", 104],
  ["Go Engineer", "Kestrel", "Remote, Europe", "remote", "€78k to €96k a year", 118],
  ["Backend Engineer, Maps", "Saltmarsh", "Amsterdam, Netherlands", "hybrid", "€70k to €88k a year", 130],
  ["Platform Engineer", "Fennel", "Berlin, Germany", "hybrid", "€76k to €94k a year", 150],
  ["Backend Engineer", "Brightwater", "Remote, Europe", "remote", "€70k to €90k a year", 168],
  ["Junior Backend Engineer", "Larkfield", "Amsterdam, Netherlands", "onsite", "€48k to €58k a year", 172],
  ["Staff Backend Engineer", "Oakline", "Hamburg, Germany", "hybrid", "€105k to €125k a year", 190],
  ["Backend Engineer, Identity", "Pell & Marlow", "Remote, Europe", "remote", null, 214],
  ["Platform Engineer", "Tessera", "Berlin, Germany", "hybrid", "€74k to €92k a year", 240],
  ["Backend Engineer", "Vireo", "Berlin, Germany", "hybrid", "€66k to €82k a year", 262],
  ["Frontend Engineer", "Northwind", "Berlin, Germany", "hybrid", "€70k to €88k a year", 5],
  ["Frontend Engineer, Design Systems", "Halcyon Labs", "Berlin, Germany", "hybrid", "€74k to €92k a year", 18],
  ["Full Stack Engineer", "Larkfield", "Amsterdam, Netherlands", "hybrid", "€68k to €86k a year", 40],
  ["iOS Engineer", "Copperline", "Remote, Europe", "remote", "€72k to €90k a year", 66],
  ["Android Engineer", "Copperline", "Remote, Europe", "remote", "€72k to €90k a year", 67],
  ["Data Engineer", "Brightwater", "Remote, Germany", "remote", "€74k to €92k a year", 8],
  ["Data Analyst", "Fennel", "Berlin, Germany", "hybrid", "€55k to €68k a year", 15],
  ["Senior Data Engineer", "Meridian", "Amsterdam, Netherlands", "hybrid", "€86k to €104k a year", 39],
  ["Analytics Engineer", "Oakline", "Hamburg, Germany", "hybrid", "€70k to €85k a year", 62],
  ["Machine Learning Engineer", "Vireo", "Remote", "remote", "€85k to €110k a year", 77],
  ["Data Scientist", "Saltmarsh", "Amsterdam, Netherlands", "hybrid", "€75k to €95k a year", 121],
  ["Product Manager", "Northwind", "Berlin, Germany", "hybrid", "€80k to €100k a year", 11],
  ["Product Manager, Payments", "Meridian", "Amsterdam, Netherlands", "hybrid", "€85k to €105k a year", 47],
  ["Senior Product Manager", "Tessera", "Berlin, Germany", "hybrid", "€92k to €112k a year", 83],
  ["Product Manager, Marketplace", "Ostrava Works", "Prague, Czechia", "hybrid", null, 140],
  ["Product Designer", "Halcyon Labs", "Berlin, Germany", "hybrid", "€68k to €86k a year", 13],
  ["Senior Product Designer", "Pell & Marlow", "London, United Kingdom", "hybrid", "£75k to £92k a year", 58],
  ["Product Designer", "Kestrel", "Remote, Europe", "remote", "€66k to €84k a year", 109],
  ["Brand Designer", "Fennel", "Berlin, Germany", "onsite", "€55k to €70k a year", 160],
  ["Operations Manager", "Oakline", "Hamburg, Germany", "onsite", "€60k to €75k a year", 22],
  ["Customer Support Lead", "Larkfield", "Remote, Europe", "remote", "€52k to €64k a year", 36],
  ["Logistics Coordinator", "Quill and Post", "Rotterdam, Netherlands", "onsite", "€40k to €48k a year", 55],
  ["Warehouse Shift Lead", "Oakline", "Hamburg, Germany", "onsite", "€42k to €50k a year", 70],
  ["Technical Support Engineer", "Juniper9", "Munich, Germany", "hybrid", "€55k to €68k a year", 88],
  ["Office Manager", "Tessera", "Berlin, Germany", "onsite", "€44k to €52k a year", 126],
  ["Implementation Manager", "Pell & Marlow", "London, United Kingdom", "hybrid", "£55k to £68k a year", 144],
  ["Field Technician", "Copperline", "Rotterdam, Netherlands", "onsite", "€38k to €46k a year", 180],
  ["Security Engineer", "Juniper9", "Munich, Germany", "hybrid", "€88k to €110k a year", 30],
  ["Engineering Manager, Platform", "Meridian", "Amsterdam, Netherlands", "hybrid", "€110k to €130k a year", 64],
  ["Engineering Manager", "Halcyon Labs", "Berlin, Germany", "hybrid", "€105k to €125k a year", 98],
  ["QA Engineer", "Kestrel", "Berlin, Germany", "hybrid", "€58k to €72k a year", 133],
  ["Technical Writer", "Northwind", "Remote, Germany", "remote", "€56k to €70k a year", 155],
];

function s(value: number, reason: string): Score {
  return { value, reason };
}

function kindOf(title: string): keyof typeof WORK {
  if (/data|analytics|machine/i.test(title)) return "data";
  if (/product manager/i.test(title)) return "product";
  if (/designer/i.test(title)) return "design";
  if (/engineer|writer/i.test(title) && !/support/i.test(title)) return "engineer";
  return "operations";
}

function describe(title: string, company: string): string {
  const work = WORK[kindOf(title)];
  if (!work) return "";
  const list = (lines: string[]) => lines.map((line) => `- ${line}`).join("\n");
  return [
    COMPANIES[company],
    work.about,
    "What you will do",
    list(work.does),
    "What we look for",
    list(work.asks),
    "What you get",
    list(["30 days of vacation, and people who take them", "A budget for the desk and chair you want at home"]),
    "The process is one call, one piece of paid work and one day with the team. You hear from us within a week each time.",
  ].join("\n\n");
}

export function inventedJobs(now: number): JobDetail[] {
  return ROWS.map(([title, company, place, workplace, salary, hoursAgo, score], index) => {
    const slug = company.toLowerCase().replace(/[^a-z0-9]+/g, "-");
    return {
      listingId: `lst_${String(index + 1).padStart(3, "0")}`,
      title,
      company,
      logo: logoOf(company),
      locations: index === 3 ? [place, "Berlin, Germany", "Amsterdam, Netherlands"] : [place],
      workplace,
      employment: index % 17 === 13 ? "Contract" : "Full-time",
      salary,
      postedAt: new Date(now - hoursAgo * 3_600_000).toISOString(),
      url: `https://careers.${slug}.example/jobs/${1000 + index}`,
      application: null,
      score: score ?? null,
      description: index === 15 ? null : describe(title, company),
      tailoredResume: index === 1 ? "approved" : index === 4 ? "proposed" : null,
    };
  });
}
