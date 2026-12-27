# Configuration

Almost everything is on the screen: press `e` in AIHawk. Your details, your resume, what you look for and your applications are in your AIHawk account, so the app, the [commands](cli.md), the website and your coding agent all show the same.

On this computer, AIHawk keeps these in its folder, `~/.aihawk`:

| File | What it is |
|---|---|
| `account` | The key this computer signed in with. Only you can read it. Sign out in the app, or with `aihawk logout`, and it is gone, here and at AIHawk. |
| `key` | Your OrcaRouter key, if you gave one for the scores. It goes to OrcaRouter and to nobody else. |
| `chatgpt.json` | Your sign-in to ChatGPT, if you score jobs with your plan. Only you can read it. It goes to OpenAI and to nobody else, AIHawk included. Sign out in the app (`e`, then Scores) or with `aihawk link --sign-out`, and it is ended at OpenAI too. |
| `link` | The key with which [`aihawk link`](cli.md#your-chatgpt-plan) takes work from the website. It opens nothing else in your account. Unlink this computer on the website, and it is worth nothing. |
| `applied.csv` | Every application and how it went, for a spreadsheet. AIHawk writes it again each time one changes. |
| `data/jobs.db` | What AIHawk remembers here: the scores, a copy of your applications, and the jobs an earlier version sent, so none is sent twice. |
| `data/resume.txt` | The text of your resume, for the scores. |
| `data/errors.log` | What went wrong that nobody foresaw, with your keys masked. |
| `data/install_id` | A number made at random, for [the counts below](#what-aihawk-tells-its-makers). |
| `aihawk.yaml` | The settings below. AIHawk never writes it. |

## aihawk.yaml

A missing file, or a missing key, takes the default. Restart `aihawk` after you edit the file. Keys of earlier versions are left alone.

| Key | Default | What it does |
|---|---|---|
| `decision_model` | `typesafe/jev-1.14` | The model at OrcaRouter that says how well a job fits your resume. How sure it is makes the score, from 1 to 5. |

## Scores

A score says how well a job fits your resume, from 1 to 5. It needs an AI of your own. Without one, the jobs come in the order of the search. Press `e`, then Scores, to choose:

- **Your ChatGPT plan** (new). OpenAI reads your resume and the jobs under your own account, and gives a score and its reason. Both are kept in your AIHawk account too, so the website shows them. Only the page you look at is read, because your plan has a limit. The model is yours to choose. While you are signed in, an OrcaRouter key is not used.
- **An OrcaRouter key.** OrcaRouter reads your resume and the jobs, and you pay it for that. The scores stay on this computer.

## Environment variables

| Variable | What it does |
|---|---|
| `AIHAWK_KEY` | The key to your AIHawk account, in place of the one in `account`. |
| `AIHAWK_DRY_RUN` | Set to anything, it makes a trial: you can look at everything, and no application, approval, answer or purchase is sent. |
| `AIHAWK_API` | Another address for AIHawk's API, for someone who runs it themselves. `https`, or `http` on this computer. |
| `AIHAWK_COMMAND` | How you start AIHawk, for the messages that tell you what to run. `run.sh` sets it, because it leaves no `aihawk` command on the computer. |
| `ORCAROUTER_API_KEY` | Your OrcaRouter key, in place of the one in `key`. |
| `NO_COLOR` | Set to anything, the commands print without color. |

## What AIHawk tells its makers

The app sends PostHog, a service that counts such things, these events, so that those who run AIHawk see where people get stuck. They go to the PostHog project of Tsenta, Inc., which runs the website:

- it was opened, and closed, and after how long
- the steps of a start, such as signing in, the resume (with the ending of its file name), the details, an AI for the scores, or a pack looked at and paid for, and the name of an error at one of them
- how many jobs a page of a search brought
- how many jobs were scored, how long that took, and with which model. Of a ChatGPT plan it says only that it was one

Each carries the version, your operating system and the number in `data/install_id`, which stands for this computer and for nothing else. The first also has the country your computer is set to, in two letters. Your name, email, resume, answers, the jobs, the companies, how an application ended and what you paid are in none of them, and in place of your IP address AIHawk names one that is no computer's.

There is no setting that turns this off. Nothing is counted in a trial (`AIHAWK_DRY_RUN`), or when you use the [commands](cli.md). The list, and the code that sends it, is [src/aihawk/telemetry.py](../src/aihawk/telemetry.py).

## Coming from a version that opened a browser

Earlier versions read your resume with a paid AI, searched a list of jobs they downloaded, and filled in the forms in a browser on this computer. Now your resume, your details and your applications are kept in your AIHawk account, and AIHawk finds the jobs and fills in the forms for you, away from this computer. You are told so once, before anything is sent.

- What you had told AIHawk fills in the first forms. Check it there: nothing is sent until you save.
- The jobs you applied to stay in the terminal app's list, on `s`, and it does not send them again, under any of their links. The website and your AI app do not know of them.
- The downloaded jobs, up to 2.6 GB, are deleted at the first start.
- The browser's own folder, `browser-profile`, may still be signed in to your mail. Settings offers to delete it.
