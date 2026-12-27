// Applications without a review stop at a question nobody but the person can answer, and go on once the person did.
import { ApiError } from "../../contract/errors";
import type { AnswersInput, Application, Question } from "../../contract/schema";
import { db } from "../db";
import type { Person } from "../keys";
import { type Answer, type APIError, serviceFor } from "../tsenta/client";
import { outcomeOf } from "../tsenta/outcome";
import { questionOf } from "./form";
import { applicationNow, rowOf } from "./read";
import { applyEvent, readEvent } from "./refresh";

const notWaiting = () => new ApiError(409, "not_waiting", "This application has no open questions right now.");
const invalidAnswer = (questionId: string | null, words: string) =>
  new ApiError(422, "invalid_answer", words, questionId ? { questionId } : {});

export async function answer(person: Person, applicationId: string, input: AnswersInput): Promise<Application> {
  const row = await rowOf(person, applicationId);
  if (!row.sent_id || row.state !== "accepted") throw notWaiting();
  const service = serviceFor(person.id);
  const event = await readEvent(person.id, row.id, row.sent_id);
  if (!event) throw notWaiting();
  await applyEvent(person.id, row.id, event);
  if (event.status !== "NEEDS_ANSWERS") throw notWaiting();
  const answers = checked((event.questions ?? []).map(questionOf), input.answers);
  try {
    await service.answer(row.sent_id, answers);
  } catch (error) {
    if (outcomeOf(error) === "later") throw error;
    if (outcomeOf(error) === "refused") throw refusalOf(error as APIError);
    const after = await service.application(row.sent_id).catch(() => null);
    if (after) await applyEvent(person.id, row.id, after);
    if (!after || after.eventId === event.eventId) {
      throw new ApiError(
        503,
        "unknown_outcome",
        "AIHawk could not tell whether your answers arrived. Open the application again in a minute.",
      );
    }
    return applicationNow(person, row.id);
  }
  await db().query(
    `UPDATE applications SET status = 'SUBMITTING', reads = 0, next_read_at = now() + interval '5 seconds', updated_at = now()
     WHERE id = $1 AND status = 'NEEDS_ANSWERS'`,
    [row.id],
  );
  return applicationNow(person, row.id);
}

/** Every open question has to have an answer, and one its form takes. */
function checked(questions: Question[], given: AnswersInput["answers"]): Answer[] {
  const values = new Map(given.map(({ questionId, value }) => [questionId, value]));
  const gone = given.find(({ questionId }) => !questions.some((question) => question.questionId === questionId));
  if (gone) throw invalidAnswer(gone.questionId, "The questions changed. Read them again and answer those.");
  return questions.map(({ questionId, kind, choices }) => {
    const value = [values.get(questionId) ?? []].flat().map((one) => one.trim());
    if (value.filter(Boolean).length === 0) throw invalidAnswer(questionId, "Every question needs an answer.");
    if (kind !== "choices" && value.length > 1) throw invalidAnswer(questionId, "This question takes one answer.");
    if (choices && !value.every((one) => choices.some((choice) => choice.value === one))) {
      throw invalidAnswer(questionId, "Choose one of the answers listed.");
    }
    return { questionId, value: kind === "choices" ? value : (value[0] ?? "") };
  });
}

function refusalOf({ code, status, missingFields }: APIError): ApiError {
  if (status !== 422) return notWaiting();
  const words =
    code === "missing_fields" ? "Every question needs an answer." : "The company's form does not take this answer.";
  return invalidAnswer(missingFields?.[0] ?? null, words);
}
