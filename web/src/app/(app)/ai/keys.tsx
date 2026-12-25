"use client";

import { useRouter } from "next/navigation";
import { createContext, type FormEvent, type ReactNode, type RefObject, useContext, useRef, useState } from "react";
import { type AiKeyProvider, type AiProviderId, type AiStatus, aiKeyProvider } from "@/contract/schema";
import { removeAiKey, saveAiKey } from "@/site/actions/ai";
import { PROVIDERS } from "@/site/ai-work";
import type { Refusal } from "@/site/answer";
import { Button, buttonClass } from "@/ui/button";
import { Dialog } from "@/ui/dialog";
import { Field, Select, TextInput } from "@/ui/field";
import { handFocus } from "@/ui/hand-focus";
import { useSay } from "@/ui/toast";
import { useAct } from "@/ui/use-act";
import { When } from "@/ui/when";
import { Row } from "./row";

/** With what stands below the field in view too, like what is wrong with the key. */
function show(field: HTMLInputElement | null) {
  field?.closest("details")?.setAttribute("open", "");
  field?.focus({ preventScroll: true });
  field?.scrollIntoView({ block: "center" });
}

interface Form {
  provider: AiKeyProvider;
  setProvider: (provider: AiKeyProvider) => void;
  box: RefObject<HTMLInputElement | null>;
}
const KeyForm = createContext<Form | null>(null);
const useKeyForm = () => {
  const form = useContext(KeyForm);
  if (!form) throw new Error("Keys and AddKey go inside a KeyDesk.");
  return form;
};

/** Around the page: "Replace" beside a key on top leads to the one form further down. */
export function KeyDesk({ children }: { children: ReactNode }) {
  const [provider, setProvider] = useState<AiKeyProvider>("openrouter");
  const box = useRef<HTMLInputElement>(null);
  return <KeyForm value={{ provider, setProvider, box }}>{children}</KeyForm>;
}

/** A line of the list for each key the person gave. A key is never shown again, so a new one replaces it. */
export function Keys({ keys, active }: { keys: AiStatus["keys"]; active: AiProviderId | null }) {
  const router = useRouter();
  const say = useSay();
  const { busy, run } = useAct();
  const { setProvider, box } = useKeyForm();
  const [removing, setRemoving] = useState<AiKeyProvider | null>(null);
  const remove = async () => {
    if (!removing) return;
    const answer = await run(() => removeAiKey({ provider: removing }));
    // On to where another one is added.
    if (answer.ok) handFocus(() => setRemoving(null), "#key summary");
    else setRemoving(null);
    say(answer.ok ? `Your ${PROVIDERS[removing].name} key is deleted.` : answer.message, { bad: !answer.ok });
    router.refresh();
  };
  const replace = (one: AiKeyProvider) => {
    setProvider(one);
    show(box.current);
  };
  return (
    <>
      {keys.map(({ provider: one, lastFour, addedAt, problem }) => (
        <Row
          key={one}
          tone={problem ? "failed" : "done"}
          name={PROVIDERS[one].name}
          works={one === active && !problem}
          actions={
            <>
              <Button size="sm" onClick={() => replace(one)} aria-label={`Replace the ${PROVIDERS[one].name} key`}>
                Replace
              </Button>
              <Button size="sm" onClick={() => setRemoving(one)} aria-label={`Remove the ${PROVIDERS[one].name} key`}>
                Remove
              </Button>
            </>
          }
        >
          <p>
            With your key ending in <code className="text-ink">{lastFour}</code>, added{" "}
            <When at={addedAt} ago className="whitespace-nowrap" />
          </p>
          {problem && <p className="mt-1 text-bad">{problem}</p>}
        </Row>
      ))}
      <Dialog
        open={removing !== null}
        onClose={() => setRemoving(null)}
        title={`Remove your ${removing ? PROVIDERS[removing].name : ""} key?`}
        actions={
          <>
            <Button look="danger" onClick={remove} busy={busy}>
              Remove it
            </Button>
            <Button look="quiet" onClick={() => setRemoving(null)}>
              Keep it
            </Button>
          </>
        }
      >
        <p>AIHawk deletes it. The key itself goes on working until you also delete it at the provider.</p>
      </Dialog>
    </>
  );
}

/** A key by way of OpenRouter, and one that the person brings. */
export function AddKey({ keys, first }: { keys: AiStatus["keys"]; first: boolean }) {
  const router = useRouter();
  const say = useSay();
  const { provider, setProvider, box } = useKeyForm();
  const [key, setKey] = useState("");
  const [problem, setProblem] = useState<Refusal | null>(null);
  const { busy, run } = useAct();
  const { name, keysAt } = PROVIDERS[provider];
  const replaces = keys.some((one) => one.provider === provider);
  const byWayOfOpenRouter = !keys.some((one) => one.provider === "openrouter" && !one.problem);
  const save = async (event: FormEvent) => {
    event.preventDefault();
    const answer = await run(() => saveAiKey({ provider, key: key.trim() }));
    setProblem(answer.ok ? null : answer);
    if (!answer.ok) return show(box.current);
    setKey("");
    say(`Your ${name} key works and is saved.`);
    router.refresh();
  };
  return (
    <div>
      {byWayOfOpenRouter && (
        <div className="mb-6 grid items-center gap-x-6 gap-y-3 md:grid-cols-[auto_minmax(0,1fr)]">
          {/* A plain link: this leads to another site, and must not be opened ahead of the press. */}
          <a href="/ai/openrouter/start" className={buttonClass({ look: first ? "main" : "plain" })}>
            Continue with OpenRouter
          </a>
          <p className="max-w-[60ch] text-muted text-sm leading-snug">
            One account there reaches the models of many companies. OpenRouter asks you first, then makes a key for
            AIHawk that has a spending limit and ends after 90 days. You can change both there.
          </p>
        </div>
      )}
      <form onSubmit={save}>
        <h3>{byWayOfOpenRouter ? "Or bring a key" : "Bring a key"}</h3>
        <div className="mt-2 grid max-w-3xl items-start gap-x-3 gap-y-4 sm:grid-cols-[11rem_minmax(0,1fr)_auto]">
          <Field label="Provider">
            {(control) => (
              <Select
                {...control}
                value={provider}
                onChange={(event) => {
                  setProvider(aiKeyProvider.parse(event.target.value));
                  setProblem(null);
                }}
              >
                {aiKeyProvider.options.map((one) => (
                  <option key={one} value={one}>
                    {PROVIDERS[one].name}
                  </option>
                ))}
              </Select>
            )}
          </Field>
          <Field label={replaces ? "New key" : "Key"} error={problem?.message}>
            {(control) => (
              <TextInput
                {...control}
                ref={box}
                type="password"
                required
                autoComplete="off"
                spellCheck={false}
                value={key}
                onChange={(event) => {
                  setKey(event.target.value);
                  setProblem(null);
                }}
                className="font-mono"
              />
            )}
          </Field>
          <Button type="submit" busy={busy} className="sm:mt-[1.875rem]">
            {replaces ? "Check and replace" : "Check and save"}
          </Button>
        </div>
        {problem?.code === "not_a_key" && (
          <p className="mt-3">
            <a href="#claude" className="link">
              Use your Claude plan
            </a>{" "}
            or{" "}
            <a href="#chatgpt" className="link">
              your ChatGPT plan
            </a>{" "}
            instead. AIHawk never takes a sign-in.
          </p>
        )}
        <p className="mt-3 max-w-[76ch] text-muted text-sm">
          <a href={keysAt} target="_blank" rel="noopener noreferrer" className="link text-ink">
            Make a key at {name}
          </a>
          . It is tried once, kept encrypted, and only its last four characters are ever shown.
          {provider === "anthropic" && (
            <>
              {" "}
              The Max and Ultra plans come with{" "}
              <a
                href="https://support.claude.com/en/articles/17154008"
                target="_blank"
                rel="noopener noreferrer"
                className="link text-ink"
              >
                API credits each month
              </a>
              . A key from there spends them.
            </>
          )}
        </p>
      </form>
    </div>
  );
}
