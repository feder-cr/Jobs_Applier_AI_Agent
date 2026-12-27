import type { Outputs, TaskKind } from "../../ai-tasks/tasks";
import { ApiError } from "../../contract/errors";
import type { AiTaskInput } from "../../contract/schema";
import type { Person } from "../keys";

export type Asked<Kind extends TaskKind> = Extract<AiTaskInput, { kind: Kind }>;

/**
 * One kind of task: what the AI gets to read, and what becomes of its answer. Everything in an answer is checked here,
 * whoever ran it. An ApiError is what the person reads when nothing comes of it.
 */
export interface Work<Kind extends TaskKind> {
  input(person: Person, asked: Asked<Kind>): Promise<object>;
  save(person: Person, asked: Asked<Kind>, output: Outputs[Kind]): Promise<void>;
}

export const nothingUsable = () => new ApiError(422, "no_answer", "Your AI gave no usable answer. Try again.");
