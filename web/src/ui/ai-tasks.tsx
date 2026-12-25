"use client";

import { usePathname } from "next/navigation";
import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
} from "react";
import type { AiTask, AiTaskInput } from "@/contract/schema";
import { startAiTask } from "@/site/actions/ai";
import { DONE, placeOf } from "@/site/ai-work";
import { type Answer, readJson } from "@/site/answer";
import { type AiWork, keepWork, keptWork } from "@/site/kept-work";
import { useSay } from "./toast";
import { useAct } from "./use-act";

type Kind = AiTaskInput["kind"];
interface Desk {
  work: AiWork[];
  busy: boolean;
  /** What is refused at once ends up in `work` too, as failed. */
  start: (asked: AiTaskInput[]) => Promise<void>;
}

export const isMoving = ({ state }: Pick<AiWork, "state">) => state === "waiting" || state === "working";
/** Without an answer the next look tells. A task nobody knows is long over. */
const isOver = (answer?: Answer<AiTask> | null) =>
  answer?.ok ? !isMoving(answer.value) : answer?.code === "task_not_found";
const Work = createContext<Desk>({ work: [], busy: false, start: async () => {} });

export const useAiWork = () => useContext(Work);

/** Follows what the person's own AI is doing, on whichever page they are. The work goes on without them. */
export function AiTasks({ who, children }: { who: string; children: ReactNode }) {
  const say = useSay();
  const path = usePathname();
  const { busy, run } = useAct();
  const [work, setWork] = useState<AiWork[]>([]);
  useEffect(() => {
    const join = () =>
      setWork((had) => [...had, ...keptWork(who).filter((one) => !had.some(({ taskId }) => taskId === one.taskId))]);
    join();
    window.addEventListener("storage", join); // from another tab
    return () => window.removeEventListener("storage", join);
  }, [who]);

  const moving = work
    .filter(isMoving)
    .map((one) => one.taskId)
    .join();
  useEffect(() => {
    if (!moving) return;
    let wait = 1000;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let gone = false;
    const look = async () => {
      const found = new Map(
        await Promise.all(
          moving
            .split(",")
            .map(async (id) => [id, await readJson<AiTask>(`/data/ai/tasks/${id}`).catch(() => null)] as const),
        ),
      );
      if (gone) return;
      setWork((had) =>
        had.flatMap((one) => {
          const answer = found.get(one.taskId);
          if (answer?.ok) return [{ ...one, state: answer.value.state, message: answer.value.message }];
          return isOver(answer) ? [] : [one];
        }),
      );
      keepWork(who, (had) => had.filter(({ taskId }) => !isOver(found.get(taskId))));
      next();
    };
    const next = () => {
      clearTimeout(timer);
      if (gone || document.hidden) return;
      timer = setTimeout(look, wait);
      wait = Math.min(wait * 1.3, 10_000);
    };
    const back = () => {
      wait = 200;
      next();
    };
    next();
    document.addEventListener("visibilitychange", back);
    return () => {
      gone = true;
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", back);
    };
  }, [moving, who]);

  const told = useRef(new Set<string>());
  const tell = useEffectEvent((all: AiWork[]) => {
    const news = all.filter((one) => !isMoving(one) && !told.current.has(one.taskId));
    const words = news.flatMap(({ taskId, asked, state, message }) => {
      told.current.add(taskId);
      // On the page of the task, what went wrong stands where it was asked for.
      if (state === "failed") return message && path !== placeOf(asked) ? [message] : [];
      const goesOn = asked.kind === "score_jobs" && all.some((one) => isMoving(one) && one.asked.kind === asked.kind);
      return goesOn ? [] : [DONE[asked.kind]];
    });
    for (const one of new Set(words)) say(one, { bad: news.some(({ message }) => message === one) });
  });
  useEffect(() => tell(work), [work]);

  const start = useCallback(
    async (asked: AiTaskInput[]) => {
      const add = (begun: AiWork) => (had: AiWork[]) => [...had.filter(({ taskId }) => taskId !== begun.taskId), begun];
      setWork((had) => had.filter((one) => isMoving(one) || one.asked.kind !== asked[0]?.kind));
      for (const input of asked) {
        const answer = await run(() => startAiTask(input));
        if (!answer.ok) {
          const { message } = answer;
          return setWork(add({ taskId: crypto.randomUUID(), state: "failed", message, asked: input }));
        }
        const { taskId, state, message } = answer.value;
        const begun = { taskId, state, message, asked: input };
        setWork(add(begun));
        keepWork(who, add(begun));
      }
    },
    [run, who],
  );
  return <Work value={{ work, busy, start }}>{children}</Work>;
}

/** Calls `then` once for each task of this kind that is done, to show what came of it. */
export function useWhenDone<K extends Kind>(kind: K, then: (asked: Extract<AiTaskInput, { kind: K }>) => void) {
  const { work } = useAiWork();
  const seen = useRef(new Set<string>());
  const look = useEffectEvent(() => {
    for (const { taskId, state, asked } of work) {
      if (state !== "done" || asked.kind !== kind || seen.current.has(taskId)) continue;
      seen.current.add(taskId);
      then(asked as Extract<AiTaskInput, { kind: K }>);
    }
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: looks each time the work moved on
  useEffect(() => look(), [work]);
}
