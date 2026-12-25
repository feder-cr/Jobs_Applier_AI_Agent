import type { Answer } from "./answer";

export interface Saved {
  state: "" | "Saving" | "Saved" | "Not saved";
  /** Why it is not saved, and what happens next. */
  why: string | null;
}
export interface Work {
  /** All of what the person wrote, as one text. */
  written: string;
  save: () => Promise<Answer<unknown>>;
  on: boolean;
}

/** Refusals that pass by themselves. */
const PASSING = ["rate_limited", "unavailable"];

const underway = new Set<Promise<unknown>>();
/** What pages that were just left are still saving. A page read meanwhile may show what was there before. */
export const isSaving = () => underway.size > 0;
export const allSaved = () => Promise.allSettled(underway);

/** Saves what someone writes: one save waits for the other, and one that got no answer is tried again. */
export class Saver {
  private flight: Promise<boolean> | null = null;
  private isWanted = false;
  private retry: ReturnType<typeof setTimeout> | undefined;
  private kept: string;

  constructor(
    public latest: Work,
    private readonly say: (saved: Saved) => void,
    private readonly wait = 5000,
  ) {
    this.kept = latest.written;
  }

  /** Everything is saved, and nothing is on its way. */
  get isDone() {
    return !this.flight && this.isKept;
  }
  private get isKept() {
    return !this.latest.on || this.kept === this.latest.written;
  }

  /** Saves now what has not been saved yet. True when everything is. */
  readonly flush = (): Promise<boolean> => {
    if (this.isDone) return Promise.resolve(true);
    this.isWanted = true;
    if (!this.flight) {
      const now = this.run().finally(() => {
        this.flight = null;
        underway.delete(now);
      });
      this.flight = now;
      underway.add(now);
    }
    return this.flight;
  };

  private async run(): Promise<boolean> {
    while (this.isWanted && !this.isKept) {
      this.isWanted = false;
      clearTimeout(this.retry);
      const { written, save } = this.latest;
      this.say({ state: "Saving", why: null });
      const answer = await save().catch(() => null);
      if (answer?.ok) {
        this.kept = written;
        continue;
      }
      const passes = !answer || PASSING.includes(answer.code);
      if (passes) this.retry = setTimeout(this.flush, this.wait);
      const words = answer?.message ?? "AIHawk did not answer.";
      this.say({ state: "Not saved", why: passes ? `${words} We try again by ourselves.` : words });
      return false;
    }
    if (this.isKept) this.say({ state: "Saved", why: null });
    return this.isKept;
  }
}
