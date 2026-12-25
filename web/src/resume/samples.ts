// Invented people for the tests and the pictures of the templates. The phone numbers are ones reserved for fiction.
import type { ResumeDocument } from "@/contract/schema";

/** A short career, one page. */
export const nurse: ResumeDocument = {
  basics: {
    name: "Dana Whitlock",
    label: "Registered Nurse",
    email: "dana.whitlock@example.com",
    phone: "(512) 555-0142",
    url: null,
    summary:
      "Registered nurse with six years in emergency and acute care. Calm at triage, exact with handovers, and used to teaching new staff on a busy floor.",
    location: { city: "Austin", region: "TX", countryCode: "US" },
    profiles: [{ network: "LinkedIn", url: "https://www.linkedin.com/in/example-dana" }],
  },
  work: [
    {
      name: "Lakeside Example Hospital",
      position: "Registered Nurse, Emergency",
      location: "Austin, TX",
      startDate: "2021-05",
      endDate: null,
      highlights: [
        "Triage up to 40 patients a shift in a 32-bed emergency department.",
        "Cut the median time from door to first medication from 28 to 17 minutes by rewriting the standing orders with two physicians.",
        "Train new nurses on sepsis screening; 14 have finished the program.",
      ],
    },
    {
      name: "Hillcrest Example Clinic",
      position: "Staff Nurse",
      location: "Round Rock, TX",
      startDate: "2018-08",
      endDate: "2021-04",
      highlights: [
        "Cared for five to seven patients a shift on a surgical floor.",
        "Ran the monthly wound care workshop for the night team.",
      ],
    },
  ],
  education: [
    {
      institution: "Example State University",
      studyType: "BSc",
      area: "Nursing",
      startDate: "2014-08",
      endDate: "2018-05",
      score: "3.7 / 4.0",
    },
  ],
  skills: [
    { name: "Clinical", keywords: ["Triage", "Sepsis screening", "Wound care", "IV therapy", "Telemetry"] },
    { name: "Systems", keywords: ["Epic", "Pyxis"] },
  ],
  projects: [],
  certificates: [
    { name: "Advanced Cardiac Life Support", issuer: "American Heart Association", date: "2025-03" },
    { name: "Registered Nurse License", issuer: "Texas Board of Nursing", date: "2018-07" },
  ],
  languages: [
    { language: "English", fluency: "Native" },
    { language: "Spanish", fluency: "Fluent" },
  ],
};

/**
 * A long technical career, two pages, with names and tools that break careless readers. Its first page on letter paper
 * is the picture of each template in public/resume, 480 pixels wide.
 */
export const engineer: ResumeDocument = {
  basics: {
    name: "Zofia Wójcik",
    label: "Senior Backend Engineer",
    email: "zofia.wojcik@example.com",
    phone: "+44 20 7946 0958",
    url: "https://zofia.example.com",
    summary:
      "Backend engineer with nine years in payments and logistics. I build services other teams can rely on: clear contracts, boring deployments, and numbers that reconcile at the end of the day.",
    location: { city: "London", region: null, countryCode: "GB" },
    profiles: [
      { network: "LinkedIn", url: "https://www.linkedin.com/in/example-zofia" },
      { network: "GitHub", url: "https://github.com/example-zofia" },
    ],
  },
  work: [
    {
      name: "Northmoor Freight Ltd",
      position: "Senior Backend Engineer",
      location: "London, UK",
      startDate: "2022-03",
      endDate: null,
      highlights: [
        "Led the split of a single billing service into four, cutting the median invoice run from 47 to 6 minutes for 1,900 customers.",
        "Designed an idempotent settlement workflow in Go and PostgreSQL that has reconciled £1.2bn of freight charges with no manual fixes since launch.",
        "Raised API availability from 99.6% to 99.95% by moving traffic off a shared queue and rehearsing failover every month.",
        "Mentor three engineers; two were promoted within eighteen months.",
      ],
    },
    {
      name: "Affinity Payments GmbH",
      position: "Backend Engineer",
      location: "Berlin, Germany",
      startDate: "2019-01",
      endDate: "2022-02",
      highlights: [
        "Built the refund and chargeback flow used by 340 merchants, in Java and Kafka.",
        "Reduced false fraud flags by 31% by giving reviewers the five signals they actually used, in one efficient screen.",
        "Wrote the on-call handbook the office still uses; pages per week fell from 22 to 5.",
      ],
    },
    {
      name: "Kowalczyk Software Sp. z o.o.",
      position: "Software Engineer",
      location: "Kraków, Poland",
      startDate: "2017-07",
      endDate: "2018-12",
      highlights: [
        "Shipped a C# and .NET warehouse scanner app to 60 sites in Poland and Czechia.",
        "Replaced nightly CSV imports with a Node.js event feed, so stock levels were minutes old instead of a day old.",
      ],
    },
    {
      name: "Harbour & Finch Analytics Inc.",
      position: "Software Engineer",
      location: "Toronto, Canada",
      startDate: "2015-02",
      endDate: "2017-06",
      highlights: [
        "Moved a reporting stack of 212 queries off a spreadsheet and into a tested pipeline that the finance team runs on its own.",
        "Traced a slow memory leak to a third-party driver, wrote the reproduction, and got the fix merged upstream.",
        "Set up the first automated deployment, so releases went from monthly to daily.",
        "Added request tracing in Python across eleven services.",
      ],
    },
    {
      name: "Officina Fiorentina S.r.l.",
      position: "Junior Developer",
      location: "Florence, Italy",
      startDate: "2012-09",
      endDate: "2015-01",
      highlights: [
        "Kept the order system of a family business running through two moves of its server room.",
        "Turned the five most common support questions into a one-page guide, and calls halved.",
        "Wrote the first tests for the stock module, which caught 18 faults before customers did.",
      ],
    },
    {
      name: "Trafficflow Oy",
      position: "Intern",
      location: "Helsinki, Finland",
      startDate: "2012-05",
      endDate: "2012-08",
      highlights: ["Plotted loop detector counts from 90 junctions for the city's traffic office."],
    },
  ],
  education: [
    {
      institution: "Example University of Kraków",
      studyType: "MSc",
      area: "Computer Science",
      startDate: "2010-10",
      endDate: "2012-06",
      score: "4.8 / 5.0",
    },
    {
      institution: "Example University of Kraków",
      studyType: "BSc",
      area: "Computer Science",
      startDate: "2007-10",
      endDate: "2010-07",
      score: null,
    },
  ],
  skills: [
    { name: "Languages", keywords: ["Go", "Java", "C#", "SQL", "TypeScript", "Python"] },
    { name: "Systems", keywords: ["PostgreSQL", "Kafka", "Redis", "Kubernetes", "Terraform", "AWS"] },
    { name: "Practice", keywords: ["API design", "Incident response", "Data modelling", "Mentoring"] },
  ],
  projects: [
    {
      name: "ledgerfmt",
      url: "https://github.com/example-zofia/ledgerfmt",
      date: "2020",
      description: "Open-source formatter for plain-text accounting files, 1,400 stars.",
    },
  ],
  certificates: [
    { name: "AWS Certified Solutions Architect, Professional", issuer: "Amazon Web Services", date: "2024-05" },
  ],
  languages: [
    { language: "Polish", fluency: "Native" },
    { language: "English", fluency: "Fluent" },
    { language: "German", fluency: "B2" },
  ],
};

/** A German Lebenslauf. */
export const buyer: ResumeDocument = {
  basics: {
    name: "Jörg Süßmayr",
    label: "Einkaufsleiter",
    email: "joerg.suessmayr@example.com",
    phone: "+49 30 23125 014",
    url: null,
    summary:
      "Einkaufsleiter mit zwölf Jahren Erfahrung in der Lebensmittelindustrie. Verhandlungssicher, zahlenfest und vertraut mit Lieferketten in Europa.",
    location: { city: "Köln", region: null, countryCode: "DE" },
    profiles: [{ network: "LinkedIn", url: "https://www.linkedin.com/in/example-joerg" }],
  },
  work: [
    {
      name: "Beispiel Feinkost GmbH",
      position: "Einkaufsleiter",
      location: "Köln, Deutschland",
      startDate: "2019-04",
      endDate: null,
      highlights: [
        "Führung eines Teams von sechs Einkäufern mit einem Volumen von 38 Mio. € im Jahr.",
        "Senkung der Frachtkosten um 11 % durch gebündelte Lieferungen aus Südtirol und Österreich.",
        "Einführung von SAP Ariba für 140 Lieferanten.",
      ],
    },
    {
      name: "Musterhof Großhandel AG",
      position: "Einkäufer",
      location: "Düsseldorf, Deutschland",
      startDate: "2013-09",
      endDate: "2019-03",
      highlights: [
        "Verantwortlich für Käse, Öle und Gewürze mit 320 Artikeln.",
        "Jährliche Preisverhandlungen mit 45 Erzeugern.",
      ],
    },
  ],
  education: [
    {
      institution: "Hochschule Beispielstadt",
      studyType: "Diplom",
      area: "Betriebswirtschaft",
      startDate: "2009-10",
      endDate: "2013-07",
      score: "1,8",
    },
  ],
  skills: [
    { name: "Einkauf", keywords: ["Vertragsrecht", "Lieferantenaudits", "Warengruppen"] },
    { name: "Software", keywords: ["SAP Ariba", "Excel"] },
  ],
  projects: [],
  certificates: [{ name: "Ausbildereignung", issuer: "IHK Köln", date: "2016-11" }],
  languages: [
    { language: "Deutsch", fluency: "Muttersprache" },
    { language: "Englisch", fluency: "C1" },
    { language: "Italienisch", fluency: "B1" },
  ],
};

/** The nurse's resume with the letters of other scripts and languages in it. */
export const written = (name: string, city: string, highlights: string[]): ResumeDocument => {
  const [job, ...others] = nurse.work;
  return {
    ...nurse,
    basics: { ...nurse.basics, name, location: { city, region: null, countryCode: null } },
    work: job ? [{ ...job, highlights }, ...others] : [],
  };
};
export const scripts = [
  written("Олександра Ґудзенко", "Київ", ["Провела 120 зустрічей із пацієнтами їхньою мовою.", "Ёлка, вьюга, съезд."]),
  written("Ελένη Παπαδοπούλου", "Αθήνα", ["Φρόντισα 40 ασθενείς σε κάθε βάρδια.", "Ήταν ένα δύσκολο έργο."]),
  written("Nguyễn Thị Hồng Đào", "Đà Nẵng", ["Chăm sóc bệnh nhân tại khoa cấp cứu.", "Hướng dẫn các điều dưỡng mới."]),
  written("İpek Yıldız-Çağlar", "Eskişehir", ["Gece vardiyasında ağır hastaların bakımını üstlendi."]),
  written("Ștefan Țăranu", "Brașov", ["Îngrijirea pacienților în secția de urgențe."]),
];
