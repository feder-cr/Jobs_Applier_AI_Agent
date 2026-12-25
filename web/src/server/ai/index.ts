// "Your AI": what the person's own AI worked out, and the ways it is reached. The rest of the server uses these.
import type { AiApi } from "../../contract/api";
import type { Queryable } from "../db";
import type { Person } from "../keys";
import { forgetComputer } from "./computers";
import { saveAnswerDrafts } from "./drafts";
import { deleteKey, setKey } from "./keys";
import { saveScores } from "./scores";
import { readStatus, readTask, startTask } from "./tasks";

export { answerDraftsFor } from "./drafts";
export { scoresFor } from "./scores";

export function aiApi(person: Person): AiApi {
  const status = () => readStatus(person);
  return {
    status,
    setKey: (input) => setKey(person, input).then(status),
    deleteKey: (provider) => deleteKey(person, provider).then(status),
    forgetComputer: (computerId) => forgetComputer(person, computerId).then(status),
    start: (input) => startTask(person, input),
    task: (taskId) => readTask(person, taskId),
    saveScores: (scores) => saveScores(person, scores),
    saveAnswerDrafts: (applicationId, drafts) => saveAnswerDrafts(person, applicationId, drafts),
  };
}

/** Deletes scores, drafts, tasks and AI keys, in the transaction that deletes all of the person's data. */
export async function eraseAi(personId: string, on: Queryable): Promise<void> {
  // The drafts go with their applications.
  for (const table of ["job_scores", "ai_keys", "ai_tasks", "link_codes"]) {
    await on.query(`DELETE FROM ${table} WHERE person_id = $1`, [personId]);
  }
}
