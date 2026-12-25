import { z } from "zod";
import type { AiTaskInput } from "../contract/schema";
import file from "./tasks.json";

export type TaskKind = AiTaskInput["kind"];

/** What an answer looks like once it was checked against the schema of its task in tasks.json. */
export interface Outputs {
  score_jobs: { scores: { listingId: string; reason: string; value: number }[] };
  tailor_resume: {
    headline: string;
    summary: string;
    work: { job: number; lines: { line: number; text: string }[] }[];
    skills: { group: number; keywords: string[] }[];
    projects: number[];
  };
  draft_answers: { answers: { fieldId: string; from: "resume" | "details"; quote: string; value: string[] }[] };
}

export const TASKS_VERSION = file.version;

export const instructionsFor = (kind: TaskKind): string => file.tasks[kind].instructions.join("\n");
export const schemaFor = (kind: TaskKind): object => file.tasks[kind].output;

const shapes = new Map<TaskKind, z.ZodType>();

/** The answer when it has the shape its task asks for, else null. */
export function readOutput<Kind extends TaskKind>(kind: Kind, output: unknown): Outputs[Kind] | null {
  let shape = shapes.get(kind);
  if (!shape) {
    shape = z.fromJSONSchema(schemaFor(kind) as Parameters<typeof z.fromJSONSchema>[0]);
    shapes.set(kind, shape);
  }
  const read = shape.safeParse(output);
  return read.success ? (read.data as Outputs[Kind]) : null;
}
