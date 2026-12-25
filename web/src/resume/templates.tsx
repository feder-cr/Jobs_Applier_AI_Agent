// The four templates. Each is one column of real text, drawn in the order it is read, because that is what programs
// that read resumes get right: no tables, icons or text in the margins, and a job's title comes before its dates.
import { Document, Link, Page, Text, View } from "@react-pdf/renderer";
import { type ComponentProps, type ComponentType, Fragment, type ReactNode } from "react";
import type { ResumeDocument, ResumeLook } from "@/contract/schema";
import { type Language, labels, linkTo, month, period, place, shortUrl } from "./document";

type Style = Exclude<ComponentProps<typeof View>["style"], unknown[] | undefined>;
type Section = "summary" | "work" | "education" | "projects" | "skills" | "certificates" | "languages";

/** What stands at the top of a job, a degree or a project. */
interface Head {
  title: string;
  by: string;
  where: string;
  dates: string;
  grade: string;
}

interface Row {
  name: string | null;
  dates: string;
  children: string;
}

interface Design {
  order: Section[];
  page: Style;
  name: Style;
  label: Style;
  contact: Style;
  heading: Style;
  /** The box around a heading: its rule and its space. */
  headingBox: Style;
  text: Style;
  Head: ComponentType<Head>;
  /** The space between two entries of a section. */
  between: number;
  bullets: { indent: number; gap: number; first: number; mark?: Style };
  /** Where the lines under an entry's head start. */
  body?: Style;
  /** A line of skills, certificates or languages, where it is not plain text. */
  Row?: ComponentType<Row>;
  rowGap: number;
  bold: number;
}

const joined = (parts: (string | null)[], separator = ", ") => parts.filter(Boolean).join(separator);

type HeadStyles = { title: Style; by: Style; dates: Style; grade: Style };
const SplitHead = ({ styles, title, by, where, dates, grade }: Head & { styles: HeadStyles }) => (
  <>
    <View style={{ flexDirection: "row", justifyContent: "space-between" }}>
      <Text style={{ ...styles.title, flex: 1, paddingRight: 12 }}>{title}</Text>
      <Text style={{ ...styles.dates, flexShrink: 0 }}>{dates}</Text>
    </View>
    {by || where ? <Text style={styles.by}>{joined([by, where])}</Text> : null}
    {grade ? <Text style={styles.grade}>{grade}</Text> : null}
  </>
);

/** Law, finance, public service, or anyone unsure. */
const classicHead: HeadStyles = {
  title: { fontSize: 10.5, fontWeight: 600, lineHeight: 1.3 },
  by: { fontSize: 10, fontStyle: "italic", lineHeight: 1.35 },
  dates: { fontSize: 10, lineHeight: 1.36 },
  grade: { fontSize: 10, lineHeight: 1.35 },
};
const classic: Design = {
  order: ["summary", "work", "education", "projects", "skills", "certificates", "languages"],
  page: { fontFamily: "classic", color: "#1a1a1a", paddingVertical: 44, paddingHorizontal: 56 },
  name: { fontSize: 23, fontWeight: 600, textAlign: "center", lineHeight: 1.2 },
  label: { fontSize: 11, textAlign: "center", lineHeight: 1.4 },
  contact: { fontSize: 9.5, textAlign: "center", lineHeight: 1.45 },
  heading: { fontSize: 11.5, fontWeight: 600, lineHeight: 1.2, color: "#111" },
  headingBox: {
    marginTop: 12,
    marginBottom: 5,
    paddingBottom: 2,
    borderBottomWidth: 0.6,
    borderBottomColor: "#1a1a1a",
  },
  text: { fontSize: 10, lineHeight: 1.38 },
  Head: (head) => <SplitHead {...head} styles={classicHead} />,
  between: 8,
  bullets: { indent: 11, gap: 2, first: 2 },
  rowGap: 1,
  bold: 600,
};

/** Product, design and technical work. Space does what lines do elsewhere. */
const accent = "#1f4e79";
const grey = "#4a4f55";
const modernHead: HeadStyles = {
  title: { fontSize: 10, fontWeight: 600, lineHeight: 1.4 },
  by: { fontSize: 9.5, lineHeight: 1.45, color: grey },
  dates: { fontSize: 9, lineHeight: 1.55, color: grey },
  grade: { fontSize: 9.5, lineHeight: 1.45, color: grey },
};
const modern: Design = {
  order: ["summary", "work", "projects", "education", "skills", "certificates", "languages"],
  page: { fontFamily: "modern", color: "#17191c", paddingVertical: 46, paddingHorizontal: 54 },
  name: { fontSize: 25, fontWeight: 600, lineHeight: 1.12 },
  label: { fontSize: 12.5, lineHeight: 1.4, color: accent, marginTop: 1 },
  contact: { fontSize: 9, lineHeight: 1.6, color: grey },
  heading: { fontSize: 12.5, fontWeight: 600, lineHeight: 1.2, color: accent },
  headingBox: { marginTop: 15, marginBottom: 5 },
  text: { fontSize: 9.25, lineHeight: 1.5 },
  Head: (head) => <SplitHead {...head} styles={modernHead} />,
  between: 9,
  bullets: { indent: 11, gap: 2, first: 2.5, mark: { color: accent } },
  rowGap: 1,
  bold: 600,
};

/** Long or technical careers: skills first, one line for each job, little space. */
const compact: Design = {
  order: ["summary", "skills", "work", "projects", "education", "certificates", "languages"],
  page: { fontFamily: "compact", color: "#111", paddingVertical: 36, paddingHorizontal: 42 },
  name: { fontSize: 18, fontWeight: 700, lineHeight: 1.15 },
  label: { fontSize: 10.5, lineHeight: 1.25 },
  contact: { fontSize: 10, lineHeight: 1.35 },
  heading: { fontSize: 11, fontWeight: 700, lineHeight: 1.15 },
  headingBox: { marginTop: 8, marginBottom: 2.5, paddingTop: 3, borderTopWidth: 0.5, borderTopColor: "#777" },
  text: { fontSize: 10, lineHeight: 1.24 },
  Head: ({ title, by, where, dates, grade }) => (
    <View style={{ flexDirection: "row", justifyContent: "space-between" }}>
      <Text style={{ fontSize: 10.25, lineHeight: 1.22, flex: 1, paddingRight: 10 }}>
        <Text style={{ fontWeight: 700 }}>{title}</Text>
        {by || where || grade ? ` | ${joined([by, where, grade])}` : ""}
      </Text>
      <Text style={{ fontSize: 10, lineHeight: 1.25, flexShrink: 0 }}>{dates}</Text>
    </View>
  ),
  between: 5,
  // Closer than this, some readers take the dates on the line above for a part of the first point.
  bullets: { indent: 9, gap: 1, first: 3.5 },
  rowGap: 0,
  bold: 700,
};

/** Dates in a margin of their own, as in a German Lebenslauf. */
const MARGIN = 104;
const slate = "#50545a";
const marginStyle: Style = { width: MARGIN, paddingRight: 10, fontSize: 9, lineHeight: 1.5, color: slate };
const timeline: Design = {
  order: ["summary", "work", "education", "projects", "skills", "certificates", "languages"],
  page: { fontFamily: "timeline", color: "#111", paddingVertical: 48, paddingHorizontal: 50 },
  name: { fontSize: 22, fontWeight: 600, lineHeight: 1.15 },
  label: { fontSize: 11, lineHeight: 1.4 },
  contact: { fontSize: 9, lineHeight: 1.55, color: slate },
  heading: { fontSize: 10.5, fontWeight: 600, lineHeight: 1.25 },
  headingBox: { marginTop: 14, marginBottom: 6, paddingTop: 4, borderTopWidth: 1, borderTopColor: "#111" },
  text: { fontSize: 9.25, lineHeight: 1.45 },
  // Reversed: the dates stand left of the title and still come after it in the file. Drawn first, they cost a reader
  // half of the fields.
  Head: ({ title, by, where, dates, grade }) => (
    <View style={{ flexDirection: "row-reverse" }}>
      <View style={{ flex: 1 }}>
        <Text style={{ fontSize: 9.75, fontWeight: 600, lineHeight: 1.385 }}>{title}</Text>
        {by || where ? <Text style={{ fontSize: 9.5, lineHeight: 1.42 }}>{joined([by, where])}</Text> : null}
        {grade ? <Text style={{ fontSize: 9.5, lineHeight: 1.42 }}>{grade}</Text> : null}
      </View>
      <Text style={marginStyle}>{dates}</Text>
    </View>
  ),
  between: 9,
  bullets: { indent: 10, gap: 2, first: 2 },
  body: { marginLeft: MARGIN },
  Row: ({ name, dates, children }) => (
    <View style={{ flexDirection: name ? "row" : "row-reverse" }}>
      {name ? <Text style={marginStyle}>{name}:</Text> : null}
      <Text style={{ flex: 1, fontSize: 9.5, lineHeight: 1.42 }}>{children}</Text>
      {name ? null : <Text style={marginStyle}>{dates}</Text>}
    </View>
  ),
  rowGap: 2,
  bold: 600,
};

const designs: Record<ResumeLook["template"], Design> = { classic, modern, compact, timeline };

/** Keys are for a page that changes. This one is printed once, so its parts are only numbered. */
const numbered = (parts: ReactNode[]) =>
  // biome-ignore lint/suspicious/noArrayIndexKey: as above
  parts.map((part, index) => <Fragment key={index}>{part}</Fragment>);

/** Parts that stay on one page. */
const together = (parts: ReactNode[], style?: Style) => (
  <View wrap={false} style={style}>
    {numbered(parts)}
  </View>
);

/**
 * One job, degree or project, in pieces: its head with its first point, so neither is left alone at the end of a page,
 * and its last two points, so one is not left alone on the next.
 */
const entry = (design: Design, head: Head, points: string[], extra: ReactNode, first: boolean): ReactNode[] => {
  const { indent, gap, first: top, mark } = design.bullets;
  const bullets = points.map((point, index) =>
    together(
      [
        <Text key="mark" style={{ ...design.text, ...mark, width: indent }}>
          •
        </Text>,
        <Text key="point" style={{ ...design.text, flex: 1 }}>
          {point}
        </Text>,
      ],
      { ...design.body, flexDirection: "row", marginTop: index ? gap : top },
    ),
  );
  const alone = bullets.length <= 2 ? bullets.length : 1;
  return [
    together([<design.Head key="head" {...head} />, extra, ...bullets.slice(0, alone)], {
      marginTop: first ? 0 : design.between,
    }),
    ...bullets.slice(alone, -2),
    ...(bullets.length > alone ? [together(bullets.slice(Math.max(alone, bullets.length - 2)))] : []),
  ];
};

/** The pieces of each section, in order. The first one stays with the section's heading. */
const pieces = (resume: ResumeDocument, design: Design, language: Language): Record<Section, ReactNode[]> => {
  const words = labels[language];
  const text = (children: ReactNode, style?: Style) => <Text style={{ ...design.text, ...style }}>{children}</Text>;
  const row = ({ name, dates, children }: Row, index: number) => {
    const { Row } = design;
    return (
      <View style={{ marginTop: index ? design.rowGap : 0 }}>
        {Row ? (
          <Row name={name} dates={dates}>
            {children}
          </Row>
        ) : (
          text(
            <>
              {name ? <Text style={{ fontWeight: design.bold }}>{name}: </Text> : null}
              {joined([children, dates], " | ")}
            </>,
          )
        )}
      </View>
    );
  };
  const blank = { by: "", where: "", dates: "", grade: "" };
  const skills = resume.skills
    .map(({ name, keywords }) => ({ name, keywords: keywords.filter(Boolean).join(", ") }))
    .filter(({ name, keywords }) => name || keywords);
  const spoken = resume.languages
    .filter(({ language }) => language)
    .map(({ language, fluency }) => joined([language, fluency && `(${fluency})`], " "))
    .join(", ");
  return {
    summary: resume.basics.summary ? [text(resume.basics.summary)] : [],
    work: resume.work
      .filter((job) => job.position || job.name)
      .flatMap((job, index) =>
        entry(
          design,
          {
            ...blank,
            title: job.position || job.name,
            by: job.position ? job.name : "",
            where: job.location ?? "",
            dates: period(job.startDate, job.endDate, language),
          },
          job.highlights.filter(Boolean),
          null,
          !index,
        ),
      ),
    education: resume.education
      .filter((school) => school.institution || school.studyType || school.area)
      .flatMap((school, index) => {
        const degree = joined([school.studyType, school.area], " ");
        const head = {
          ...blank,
          title: degree || school.institution,
          by: degree ? school.institution : "",
          dates: period(school.startDate, school.endDate, language),
          grade: school.score ? `${words.grade}: ${school.score}` : "",
        };
        return entry(design, head, [], null, !index);
      }),
    projects: resume.projects
      .filter((project) => project.name)
      .flatMap((project, index) => {
        const extra = (
          <>
            {project.url ? (
              <View style={design.body}>
                {text(
                  <Address to={linkTo(project.url)} color={design.page.color}>
                    {shortUrl(project.url)}
                  </Address>,
                )}
              </View>
            ) : null}
            {project.description ? <View style={design.body}>{text(project.description)}</View> : null}
          </>
        );
        return entry(
          design,
          { ...blank, title: project.name, dates: month(project.date, language) },
          [],
          extra,
          !index,
        );
      }),
    skills: skills.map(({ name, keywords }, index) =>
      row({ name: keywords ? name : null, dates: "", children: keywords || name }, index),
    ),
    certificates: resume.certificates
      .filter(({ name }) => name)
      .map(({ name, issuer, date }, index) =>
        row({ name: null, dates: month(date, language), children: joined([name, issuer], " | ") }, index),
      ),
    languages: spoken ? [row({ name: null, dates: "", children: spoken }, 0)] : [],
  };
};

const Address = ({ to, color, children }: { to: string | null; color?: string; children: string }) =>
  to ? (
    <Link src={to} style={{ color, textDecoration: "none" }}>
      {children}
    </Link>
  ) : (
    children
  );

const Contact = ({
  basics,
  design,
  language,
}: {
  basics: ResumeDocument["basics"];
  design: Design;
  language: Language;
}) => {
  const { phone, email } = basics;
  const reach = [
    { text: place(basics.location, language), to: null },
    { text: phone, to: `tel:${phone?.replace(/[^+\d]/g, "")}` },
    { text: email, to: `mailto:${email}` },
  ];
  const urls = [...basics.profiles.map(({ url }) => url), basics.url];
  const web = urls.map((url) => ({ text: url && shortUrl(url), to: url && linkTo(url) }));
  // Links on their own line: one long line wraps and leaves a bar hanging at its end.
  return (
    <View style={{ marginTop: 3 }}>
      {[reach, web].map((line, number) => (
        <Text key={number ? "web" : "reach"} style={design.contact}>
          {line
            .filter(({ text }) => text)
            .map(({ text, to }, index) => (
              <Text key={text}>
                {index ? " | " : ""}
                <Address to={to} color={design.contact.color ?? design.page.color}>
                  {text ?? ""}
                </Address>
              </Text>
            ))}
        </Text>
      ))}
    </View>
  );
};

export const ResumePdf = ({ resume, look, date }: { resume: ResumeDocument; look: ResumeLook; date: Date }) => {
  const design = designs[look.template];
  const words = labels[look.language];
  const sections = pieces(resume, design, look.language);
  return (
    <Document
      title={`${resume.basics.name} ${words.title}`.trim()}
      author={resume.basics.name}
      language={look.language}
      creationDate={date}
    >
      <Page size={look.paper === "letter" ? "LETTER" : "A4"} style={design.page}>
        <Text style={design.name}>{resume.basics.name}</Text>
        {resume.basics.label ? <Text style={design.label}>{resume.basics.label}</Text> : null}
        <Contact basics={resume.basics} design={design} language={look.language} />
        {design.order.map((section) => {
          const [first, ...rest] = sections[section];
          if (!first) return null;
          const heading = (
            <View key="heading" style={design.headingBox} minPresenceAhead={36}>
              <Text style={design.heading}>{words[section]}</Text>
            </View>
          );
          // A group of skills may be longer than a page, so it is the one thing that may break after its heading.
          return (
            <Fragment key={section}>
              {numbered(section === "skills" ? [heading, first] : [together([heading, first])])}
              {numbered(rest)}
            </Fragment>
          );
        })}
      </Page>
    </Document>
  );
};
