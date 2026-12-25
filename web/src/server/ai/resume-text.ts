import type { Person } from "../keys";
import { countAgainst } from "../limits";
import { readPdf } from "../pdf-text";
import { getResume } from "../resume-file";
import { clean } from "../text";

/** The words of the resume that goes with applications. Empty when it is a picture of a page. */
export async function resumeText(person: Person): Promise<{ fileName: string; text: string }> {
  const { bytes, fileName } = await getResume(person);
  await countAgainst("resume", person.id);
  return { fileName, text: clean((await readPdf(bytes))?.text ?? "").slice(0, 60_000) };
}
