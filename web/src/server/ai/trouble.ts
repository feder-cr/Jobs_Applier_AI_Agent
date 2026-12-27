// What went wrong with a task of the person's own AI, in the words they read.

export class AiTrouble extends Error {
  override name = "AiTrouble";
  constructor(
    message: string,
    /** `soon`: asking again in a while may help. `answer`: it will not. */
    readonly kind: "soon" | "answer",
  ) {
    super(message);
  }
}

export const noAnswer = () => new AiTrouble("Your AI gave no usable answer. Try again.", "answer");
