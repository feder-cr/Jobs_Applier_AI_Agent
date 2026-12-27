# The link protocol

How a program on a person's computer does AI work for their account on the website: `aihawk link`, with their ChatGPT plan or their Claude plan. Everything goes out from the computer. The website never connects to it, and it opens no port.

The addresses are under `https://aihawk.app/api/v1`. Bodies are JSON. A refusal is `{ "code", "message" }`, with the message ready to show. While the website offers neither plan, every address below answers 404 `not_found`.

## What the computer accepts

A **kind** and its **data**, and nothing else. The three kinds, their instructions and the schemas of their answers are in the program's own copy of [`web/src/ai-tasks/tasks.json`](../web/src/ai-tasks/tasks.json). The website never sends a prompt, a command, a path, an address, a model or a tool, and a program must ignore anything it does not know. If the website were broken into, the attacker would get jobs scored, and no shell.

The data contains text that strangers wrote. Give the model no tools, hold it to the schema, and pass the data as the user's message, apart from the instructions.

Sign-ins to ChatGPT and Claude stay on the computer. They are never part of any request here. For Claude, the program runs the person's own Claude Code as it is, with no tools, no settings, hooks or servers of theirs, and without `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN` or `ANTHROPIC_BASE_URL`, and never reads its files.

## Link

1. `POST /link/start` `{ "device": "Jane's laptop" }`
   → `{ "secret", "code", "url", "expiresInSeconds": 600, "askAgainAfterSeconds": 5 }`

   Show `code` (seven characters, `K7M-4QXR` reads better than `K7M4QXR`) and open or show `url`. Do not put the code into the address: typing it is what shows that the person sits at this computer. Keep `secret` in memory only.

2. The person signs in at `url`, types the code, sees the name of the device, where it is and when it asked, and says yes.

3. `POST /link/poll` `{ "secret" }` every `askAgainAfterSeconds`
   → `{ "state": "waiting" }`, and once they said yes `{ "state": "linked", "apiKey", "email" }`

   The key is handed out once. Store it readable by the person alone, and say which `email` the computer now works for. 404 `code_expired`: start again.

The key opens only the addresses below. It cannot read a profile, apply, buy or read mail. The person sees the computer on the website and can unlink it there.

## Work

All of these need `Authorization: Bearer <apiKey>`. 401 `signed_out` at any time means that the computer was unlinked: delete the key and stop.

**`POST /link/hello`** `{ "tasksVersion": 1, "plan": "chatgpt" | "claude", "state": "ready" | "signed_out" | "limit" }` → 204

First, and again whenever `plan` or `state` changes: only a computer that is `ready` is given work, and only work that was asked of its plan. A computer works with one plan at a time. `tasksVersion` is `version` in the program's `tasks.json`. 409 `update_needed`: the website has another one, so ask the person to update. 409 `plan_not_offered`: the website does not take work from this plan, so show the message and stop. An older program sends `{ "tasksVersion", "chatgpt": state }`, which means the ChatGPT plan.

**`GET /link/next`** → 200 with a task, or 204 after at most 25 seconds. Ask again at once after either. Set the timeout of the request to 40 seconds.

```json
{ "taskId": "…", "kind": "score_jobs", "input": { "resume": "…", "jobs": [] }, "answerWithinSeconds": 240 }
```

A computer that has not asked for a minute, and has no task in hand, counts as switched off. An account has at most two tasks running at once. 409 `plan_not_offered`: the website stopped taking work from this computer's plan, so show the message and stop.

**`POST /link/tasks/{taskId}/result`** with one of

- `{ "output": { … } }`, exactly as the schema of the kind has it, up to 256 KB
- `{ "problem": "signed_out" }`, `{ "problem": "limit" }` or `{ "problem": "failed" }`

→ `{ "taskId", "kind", "state": "done" | "waiting" | "failed", "message" }`

The website checks the answer again and keeps what holds. `message` says what was wrong with it. When the reply gets lost, send the same again: it changes nothing twice. 404 `task_not_found`: it took too long and went to someone else, so drop it.

## Between requests

On a lost connection or a 5xx, wait 1, 2, 4 and so on up to 60 seconds, with some chance in it. On a 429, wait `Retry-After`. Run once for each account and computer.

## The kinds

| Kind | Data | Answer |
| --- | --- | --- |
| `score_jobs` | `resume` (text), `jobs` (up to 10: `listingId`, `title`, `company`, `locations`, `workplace`, `employment`, `salary`, `description`) | a score from 1 to 5 and a reason for each job |
| `tailor_resume` | `resume` (numbered parts, without name and contact), `job` | numbers of the lines to show, with their new words |
| `draft_answers` | `resume` (text), `details` (lines), `job` (`title`, `company`), `questions` (`fieldId`, `section`, `question`, `kind`, `options`) | answers, each with the words it is based on |

A resume is at most 60,000 characters and a description 6,000.
