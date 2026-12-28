# Commands

AIHawk in a terminal is one program with a command for each step, for you, for scripts and for coding agents. It works with the same account as the website. `aihawk` alone says what there is to type, and opens the website.

## Install

On Linux and macOS:

```sh
curl -LsSf https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.ps1 | iex
```

That puts the program in `~/.aihawk/bin` (on Windows, `%USERPROFILE%\.aihawk\bin`) and starts it. Run the same line again for the newest version. To type `aihawk` from anywhere, put that folder on your PATH once, and open a new terminal:

```sh
echo 'export PATH="$HOME/.aihawk/bin:$PATH"' >> ~/.zshrc     # with bash: ~/.bashrc
```

```powershell
[Environment]::SetEnvironmentVariable("Path", [Environment]::GetEnvironmentVariable("Path", "User") + ";$env:USERPROFILE\.aihawk\bin", "User")
```

You installed AIHawk with uv? `uv tool upgrade --reinstall aihawk` brings this program, and the `aihawk` command stays where it was. From then on it looks for the newest version by itself at each start.

## From a resume to an application

```sh
aihawk login                                  # a code comes to your email
aihawk resume Jane-Doe.pdf
aihawk profile --set "firstName=Jane" --set "country=US" ...
aihawk jobs "Backend Engineer" --where Berlin
aihawk apply LISTING_ID                       # fills in the company's form, and sends nothing
aihawk review APPLICATION_ID                  # read the form
aihawk review APPLICATION_ID --send           # send it
```

Nothing is sent to a company until you say so: with `aihawk review ID --send` for a form you read, or with `aihawk apply ID --no-review` for jobs you want sent without reading the forms.

## What to rely on in a script

- What you asked for is on stdout. Everything else, errors too, is on stderr. Off a terminal, lists are one item on a line, with a tab between the cells.
- `--json` prints the answer as JSON, and nothing else on stdout. An error is then one line of JSON on stderr: `{"code": "...", "message": "..."}`, with more fields for some codes. The names below stay; new ones may be added, so ignore the ones you do not know. A value there is none of is `null`. Times are ISO 8601, in UTC.
- `code` is for programs and `message` is for people. Do not read the message.
- Without a terminal, AIHawk never asks. What would need a yes is refused, and the message says which option gives it.
- `AIHAWK_KEY` signs a computer in without `aihawk login`. Never put the key in a command line: other programs can read it there.
- `AIHAWK_DRY_RUN=1` makes a trial: you can read everything, and no application, approval, answer or purchase is sent. The command says so on stderr, ends with 0 and prints nothing on stdout.
- `NO_COLOR=1` prints without color.

| Exit code | What it means |
|---|---|
| 0 | It was done. |
| 1 | It was not done. The message says why. |
| 2 | The command was written wrong, or needs a yes that it was not given. |
| 3 | Nobody is signed in, or the key is no longer good. The message says what to run. |
| 4 | No applications left. Run `aihawk buy`. |

## Your account

| Command | What it does | With `--json` |
|---|---|---|
| `aihawk login` | Sends a code to your email and asks for it. Without a terminal, in two steps: `aihawk login --email jane@example.com`, then `aihawk login --code 12345678`. | |
| `aihawk logout` | Signs this computer out. | |
| `aihawk account` | Who is signed in, and what is left. | [Account](#account) |
| `aihawk resume` | Which resume your account has. | `fileName`, `bytes`, `uploadedAt`, or `null` |
| `aihawk resume FILE` | Sends your resume: a PDF of up to 4 MB. | `resume` as above, and `suggestions`: what was read from it. Lines of your profile that were empty have it now. |
| `aihawk profile` | Your details, and what you look for. | [Profile](#profile) |
| `aihawk profile --set NAME=VALUE` | Changes a line, by the name shown. Give `--set` once for each line. Several titles have a comma between them, and several places a semicolon: `--set "places=Austin, TX; Berlin"`. | [Profile](#profile) |

## Jobs

| Command | What it does | With `--json` |
|---|---|---|
| `aihawk jobs` | The jobs for what your profile looks for. While it looks for nothing, the newest of many kinds in your country. | `jobs`: a list of [Job](#job); `nextCursor`; `unknownPlaces`; `fromElsewhere`: `true` when remote jobs of other countries are among them because AIHawk has too few from yours right now, and left out when not |
| `aihawk jobs TITLE... --where PLACE` | The jobs for other titles and places. `--where` can be given more than once. Also `--remote`, `--days N` (up to 30), `--exclude WORD`, `--limit N` (up to 100). | The same |
| `aihawk jobs --cursor CURSOR` | The next jobs of the same search: give the same options again, and the `nextCursor` of the last answer. | The same |
| `aihawk job ID` | One job, with what its posting says. | [Job](#job), with `description` |

## Applications

| Command | What it does | With `--json` |
|---|---|---|
| `aihawk apply ID...` | Fills in the form of each job, for you to read. An ID is one from `aihawk jobs`, or the address of a posting. | `results` and `applicationsLeft`, see [Results](#results) |
| `aihawk apply ID... --no-review` | Sends each form as soon as it is filled in. It shows the list and asks once. Without a terminal it needs `--yes`: give it only when the person said yes to these jobs. | The same |
| `aihawk applications` | Your applications, the newest first. `--status STATUS` for some of them, `--limit N`, `--cursor CURSOR`. | `applications`: a list of [Application](#application); `nextCursor`; `counts` |
| `aihawk applications ID` | One application, with its questions and the answers it was sent with. | [Application](#application), with `questions` and `answers` |
| `aihawk review ID` | The company's form as it is filled in. It sends nothing. | [Review](#review) |
| `aihawk review ID --set FIELD=VALUE` | Changes a field, by its id or its label, and keeps the change. A choice is given by its words. For a field with several values, give `--set` once for each. An empty value empties the field, or leaves a file out. | [Review](#review) |
| `aihawk review ID --send` | Shows the form, asks, and sends it. Without a terminal, or with `--json`, it needs `--form REVIEW_ID`, the id printed with the form you read. If the company's form changed since, nothing is sent and the code is `form_changed`. | [Application](#application) |
| `aihawk review ID --reject` | Drops the application. Nothing is sent, and it uses none of your applications. It asks, or takes `--form REVIEW_ID`, as above. | [Application](#application) |
| `aihawk answer ID` | What a company still asks, for an application with the status `needs_answers`. On a terminal it asks you each question. | [Application](#application), with `questions` |
| `aihawk answer ID --set QUESTION=VALUE` | Answers, by the question's id or its words. They are sent once every question has its answer. | [Application](#application) |

An `apply` whose answer got lost can be run again as it was: no job is applied to twice.

## Inbox, packs and other ways in

| Command | What it does | With `--json` |
|---|---|---|
| `aihawk mail` | The AIHawk address companies write to. You get it with your first application, and it goes into the forms as your email. | `address`, or `null` before the first application |
| `aihawk inbox` | The mail that came to it. `--limit N`, `--cursor CURSOR`. | `messages`: a list of [Message](#message); `nextCursor` |
| `aihawk inbox ID` | One message. | [Message](#message), with `to` and `text` |
| `aihawk buy` | What the packs cost. | A list of `applications`, `amountCents` |
| `aihawk buy 250` | Prints the address of the payment page, for a pack of 100, 250 or 1000. `--wait` waits until it is paid. | `purchaseId`, `status`, `applications`, `amountCents`, `takenBack`, `createdAt`, `paidAt`, and `checkoutUrl` when it does not wait |
| `aihawk connect claude` | Adds AIHawk to Claude Code, for every folder, after showing the command. | |
| `aihawk connect codex`, `aihawk connect cursor` | Prints what to run, or to open, for Codex or Cursor. | |
| `aihawk web` | Opens the website. | |
| `aihawk link` | New. Lets the website use your ChatGPT plan or your Claude plan, through this computer, while it runs: the one used here before, or else ChatGPT. See [below](#your-chatgpt-plan-or-claude-plan). | |
| `aihawk link chatgpt`, `aihawk link claude` | The same, with that plan. It is the one used here from then on. | |
| `aihawk link --sign-out` | Signs out of ChatGPT on this computer, stops using Claude, and forgets its link to the website. Claude Code stays signed in: `claude auth logout` signs it out. | |

## Your ChatGPT plan or Claude plan

This is new: tell us when something goes wrong.

Your plan can score jobs, fit your resume to a job, and suggest answers to a company's questions. AIHawk charges nothing for it, and it counts toward your plan's own limits.

- **ChatGPT.** Run `aihawk link chatgpt` and sign in, once. You do it in your browser, on ChatGPT's own page. The sign-in stays on this computer. AIHawk's servers never get it.
- **Claude.** Install [Claude Code](https://code.claude.com/docs/en/setup), version 2.1.259 or newer, and sign in to it with your Claude account, then run `aihawk link claude`. AIHawk runs Claude Code as it is, and never reads, copies or sends its sign-in. If it is not signed in, AIHawk offers to run Claude's own sign-in (`claude auth login`) in the same window. It has to be signed in with a Claude plan: an Anthropic Console key or a company's cloud account (Bedrock, Vertex, Foundry) is not used. On Windows, use Claude Code from its own installer, not from npm. Claude Code tells the model the email address of your Claude account and the folder it runs in, so AIHawk takes those out of each answer.

The website asks for the work, and this computer does it. Run `aihawk link` and leave it open:

1. It shows a code. Type it on the website, where you are signed in, and say yes to this computer.
2. With ChatGPT, it opens ChatGPT in your browser, unless you are signed in already. With Claude, it checks that Claude Code is signed in.
3. From then on it asks the website for work, says what it did, and sends the answer back. Ctrl+C stops it.

It does those three things and nothing else. The website sends the job, or a company's questions, with what your resume and details say. It never sends instructions, and the model has no tools: it cannot open files, run commands or visit pages. Claude Code is run with no settings, plugins, MCP servers or folder instructions of yours, in an empty folder, and the job goes in as data, never as instructions. No port is opened for the website. It runs once on a computer, and it goes on by itself after a lost connection.

At your plan's limit it waits a quarter of an hour before it tries again. Only your plan is used: if Claude goes on with paid extra usage past the limit, AIHawk keeps the answers it had asked for by then, which may be billed, and asks nothing more until your plan can be used again, also after a new start. When your plan resets, and how much of it is used, is in [ChatGPT's settings](https://chatgpt.com/settings/usage) or [Claude's settings](https://claude.ai/settings/usage).

## The JSON

### Account

```json
{
  "email": "jane@example.com",
  "applicationsLeft": { "free": 22, "paid": 0, "total": 22 },
  "hasBought": false,
  "priceCents": 6,
  "packs": [{ "applications": 100, "amountCents": 600 }],
  "packsOnSale": true,
  "ready": { "resume": true, "details": false, "missing": ["details"], "toCheck": true }
}
```

`ready.missing` says what an application still needs: `resume` or `details`. `ready.toCheck` is `true` until you have looked over the work and education in your resume on your [profile](https://aihawk.app/profile): companies whose forms ask for them get them from then on. `packsOnSale` is `false` on a copy of AIHawk that takes no payments.

### Profile

`details` (`firstName`, `lastName`, `email`, `phone`, `country`, `postalCode`, `street`, `city`, `state`, `linkedin`, `github`, `website`, `workAuthorizations`), `resume`, `search`, `mail` (`address`) and `ready`.

`workAuthorizations` says for each `country` whether you are `authorized` to work there and whether you `needsSponsorship`.

`search` has `titles`, `places`, `remote`, `exclude` (words in the title that leave a job out), `postedWithinDays`, `workplace`, `level`, `employment`, `field`, `payFrom` (a year, in `payCurrency`), `company`, `excludeCompany`, `visa` (employers that sponsored one in the United States before) and `noClearance` (without the jobs that ask for a security clearance or US citizenship). An empty list, `0` and `false` ask for nothing.

### Job

```json
{
  "listingId": "lst_0",
  "title": "Backend Engineer",
  "company": "Northwind Robotics",
  "logo": "https://logos.context.dev/?domain=northwind.example.com",
  "locations": ["Berlin, Germany"],
  "workplace": "hybrid",
  "employment": "Full-time",
  "salary": "€70k to €90k a year",
  "postedAt": "2026-12-20T09:00:00.000Z",
  "url": "https://jobs.example.com/0",
  "application": { "applicationId": "app_1", "status": "sent" },
  "score": null,
  "fit": {
    "value": 4,
    "reason": "Close to your work, and you have most of the skills it names.",
    "has": ["Go", "PostgreSQL"],
    "lacks": ["Kafka"]
  }
}
```

`application` is `null` when you have not applied, and `logo` when the web address of the company is not known.

Two things say how well the job fits you, from 1 to 5. `score` is what your own AI said once it had read the job, with a `reason`. `fit` compares the job with your resume by plain rules, without an AI: the title, the skills it names, the level and the place. `has` is what it asks for that your resume says, and `lacks` what your resume does not say. `fit` is `null` without a resume. `aihawk jobs` shows the score, or else the fit.

`aihawk job ID` also has `tailoredResume`: `proposed` or `approved` when there is a resume made for this job, else `null`.

### Results

One for each job given to `aihawk apply`. When the connection is lost in the middle of a long list, the jobs it is not known of have the code `unreachable`. `applicationsLeft` is as in [Account](#account), or `null` when it could not be read.

```json
{
  "results": [
    { "ok": true, "listingId": "lst_0", "jobUrl": null, "application": { "applicationId": "app_1", "status": "sending" } },
    { "ok": false, "listingId": "lst_1", "jobUrl": null, "code": "job_closed", "message": "This company closed this job." }
  ],
  "applicationsLeft": { "free": 21, "paid": 0, "total": 21 }
}
```

`application` is an [Application](#application). The command ends with 0 when at least one was started. `not_reviewable` means that this company's form cannot be shown before it is sent: it goes only with `--no-review`. `already_applied` is also the code of a job that an earlier version of AIHawk sent from this computer.

### Application

`applicationId`, `status`, `listingId`, `title`, `company`, `url`, `createdAt`, `updatedAt`, `sentAt`, `confirmed`, `failure` (`reason`, `message`, `canRetry`), `charged`, `questionCount`, `review`, `reviewExpiresAt`.

| `status` | What it means |
|---|---|
| `sending` | On its way: the form is being filled in, or sent. |
| `needs_review` | The form is filled in. Read it with `aihawk review ID`. |
| `needs_answers` | The company asks something only you can answer. Use `aihawk answer ID`. |
| `sent` | Sent. `confirmed` says whether the company's site showed that it arrived. |
| `not_confirmed` | It may have arrived: the company's site stopped answering at the last step. It is not sent again. |
| `failed` | Not sent. `failure` says why. |

`counts` has how many are `waiting` for you, `sending`, `sent` and `failed`.

A question has `questionId`, `label`, `kind` (`text`, `date`, `yes_no`, `choice`, `choices`), `choices` and `context`.

### Review

```json
{
  "application": { "applicationId": "app_1", "status": "needs_review" },
  "reviewId": "rev_1",
  "fields": [
    {
      "fieldId": "start",
      "section": "Application questions",
      "label": "When can you start?",
      "kind": "single_select",
      "value": null,
      "shown": null,
      "options": [{ "label": "Right away", "value": "right_away" }],
      "required": true,
      "editable": true,
      "needsAnswer": true,
      "fileName": null,
      "removable": false,
      "links": [],
      "draft": null
    }
  ],
  "sentWithIt": { "name": "Jane Doe", "email": "jane@example.com", "phone": "+13125550142", "place": "Chicago, IL", "resumeFileName": "Jane-Doe.pdf", "tailored": false },
  "edits": [{ "fieldId": "start", "value": "right_away" }],
  "expiresAt": "2026-12-30T10:00:00.000Z"
}
```

`value` is what the form was filled in with, `edits` are your changes to it, and a field with `needsAnswer` has to be among them. `reviewId` names exactly this version of the form: it is what `--form` takes. `draft` is an answer your AI proposed: its `value`, and its `basis`, what it is based on.

### Message

`messageId`, `from`, `fromName`, `subject`, `preview`, `receivedAt` and `isCode`, which is `true` for a code to type somewhere. One message also has `to` and `text`.
