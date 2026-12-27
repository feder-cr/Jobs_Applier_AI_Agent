import { join } from "node:path";
import { Font, renderToBuffer } from "@react-pdf/renderer";
import { ApiError } from "@/contract/errors";
import type { ResumeDocument, ResumeLook } from "@/contract/schema";
import { cleanDocument, refuseTooLong, texts } from "./document";
import { ResumePdf } from "./templates";

/** Each template's fonts, registered under the template's name. */
const fonts: Record<ResumeLook["template"], { file: string; fontWeight: number; fontStyle?: "italic" }[]> = {
  classic: [
    { file: "serif-400", fontWeight: 400 },
    { file: "serif-400-italic", fontWeight: 400, fontStyle: "italic" },
    { file: "serif-600", fontWeight: 600 },
  ],
  modern: [
    { file: "sans-400", fontWeight: 400 },
    { file: "sans-600", fontWeight: 600 },
  ],
  compact: [
    { file: "narrow-400", fontWeight: 400 },
    { file: "narrow-700", fontWeight: 700 },
  ],
  timeline: [
    { file: "grid-400", fontWeight: 400 },
    { file: "grid-600", fontWeight: 600 },
  ],
};
const folder = join(process.cwd(), "src/resume/fonts");
for (const [family, faces] of Object.entries(fonts))
  for (const { file, ...face } of faces) Font.register({ family, ...face, src: join(folder, `${file}.ttf`) });

// A word stays whole: a hyphen in the file is a hyphen in what a program reads. Only what is wider than a page breaks.
const WIDEST = 40;
Font.registerHyphenationCallback((word) =>
  (word.match(new RegExp(`.{1,${WIDEST}}`, "gsu")) ?? [word]).map((string) => ({ string, hyphen: null })),
);

/** The characters of a resume that a template's fonts do not have. The renderer would print a wrong letter instead. */
export const unprintable = async (resume: ResumeDocument, look: ResumeLook): Promise<string[]> => {
  const faces = await Promise.all(
    fonts[look.template].map(async ({ file: _, ...face }) => {
      await Font.load({ fontFamily: look.template, ...face });
      return Font.getFont({ fontFamily: look.template, ...face })?.data;
    }),
  );
  const characters = new Set(texts(resume).flatMap(([, text]) => [...text.replaceAll(" ", "")]));
  return [...characters].filter((character) =>
    faces.some((face) => !face?.hasGlyphForCodePoint(character.codePointAt(0) ?? 0)),
  );
};

/** The resume as a PDF. The same resume on the same day is the same file, byte for byte. */
export const renderResume = async (document: ResumeDocument, look: ResumeLook): Promise<Uint8Array> => {
  const resume = cleanDocument(document);
  refuseTooLong(resume);
  const missing = await unprintable(resume, look);
  if (missing.length)
    throw new ApiError(
      422,
      "cannot_print",
      `This template cannot print these characters: ${missing.slice(0, 20).join(" ")}. Write them another way or take them out, or use a PDF of your own.`,
      { characters: missing.slice(0, 20) },
    );
  const today = new Date(new Date().toISOString().slice(0, 10));
  return new Uint8Array(await renderToBuffer(<ResumePdf resume={resume} look={look} date={today} />));
};
