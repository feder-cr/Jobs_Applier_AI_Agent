<div align="center">
<picture>
  <source media="(max-width: 1239px) and (prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/aihawk-phone-dark.gif">
  <source media="(max-width: 1239px)" srcset="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/aihawk-phone-light.gif">
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/aihawk-dark.gif">
  <img alt="A short film of AIHawk's website. In a list of jobs for Backend Engineer in Berlin and Amsterdam, one is picked, and AIHawk prepares the application. The company's form comes back filled in, with one question left for the person, who answers it and presses send. The hawk at the side flies off with the application, and the list shows it as sent and confirmed. The person and the companies are invented." src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/aihawk-light.gif" width="100%">
</picture>
<h3 align="center">An AI job application bot: automated job search, then it fills in the applications to the jobs that match your resume. You read each one and press send.</h3>

<a href="https://aihawk.example"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/aihawk-banner-dark.png">
  <img alt="AIHawk. The hawk does the forms. You press send. Every job is free to browse. So are your first 25 applications." src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/aihawk-banner-light.png" width="760">
</picture></a>

<a href="https://tsenta.com"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/sponsor-tsenta-dark.png">
  <img alt="Tsenta, the API behind AIHawk's jobs and applications (sponsored)" src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/sponsor-tsenta-light.png" width="560">
</picture></a><br>
<sub>Sponsored</sub>

Tsenta sponsors AIHawk. Its API finds the jobs and sends the applications.

<a href="https://decodo.com/deals/residential-offer?utm_medium=affiliate&utm_source=Federico+Elia&promoter_id=15854270&fpr=7859773"><img alt="Decodo residential proxies, free trial (sponsored)" src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/decodo-residential-proxies-trial.png" width="560"></a><br>
<sub>Sponsored</sub>

<sub>FEATURED IN</sub><br>
<a href="https://www.businessinsider.com/aihawk-applies-jobs-for-you-linkedin-risks-inaccuracies-mistakes-2024-11"><b>Business Insider</b></a> ·
<a href="https://techcrunch.com/2024/10/10/a-reporter-used-ai-to-apply-to-2843-jobs/"><b>TechCrunch</b></a> ·
<a href="https://www.semafor.com/article/09/12/2024/linkedins-have-nots-and-have-bots"><b>Semafor</b></a> ·
<a href="https://www.wired.it/article/aihawk-come-automatizzare-ricerca-lavoro/"><b>Wired</b></a> ·
<a href="https://www.theverge.com/2024/10/10/24266898/ai-is-enabling-job-seekers-to-think-like-spammers"><b>The Verge</b></a> ·
<a href="https://www.vanityfair.it/article/intelligenza-artificiale-candidature-di-lavoro"><b>Vanity Fair</b></a> ·
<a href="https://www.404media.co/i-applied-to-2-843-roles-the-rise-of-ai-powered-job-application-bots/"><b>404 Media</b></a>
</div>

---

## What it is

One account, and three ways to use it. What you start in one shows up in the others.

- **The website**, [aihawk.example](https://aihawk.example). Nothing to install, and it works on a phone.
- **The terminal**: an app for the keyboard, and [commands](docs/cli.md) for scripts and coding agents.
- **The app you already use**: Claude, ChatGPT, Codex or Cursor, through [AIHawk's MCP server](docs/connect.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/website-jobs-dark.png">
  <img alt="The website, on one screen. At the side are the hawk and every place: jobs, applications, inbox, resume, profile and your AI. Beside it a list of jobs for Backend Engineer and Platform Engineer, each with how well it fits, and at the right the open one, with a button to prepare the application. People and companies are invented." src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/website-jobs-light.png" width="100%">
</picture>

## How it works

Give it your resume. The job search finds the postings, you pick, and it fills in each job application on the company's own form. You read the form, and then it goes.

| Step | What happens |
|---|---|
| **1. Reads your resume** | Takes your name, your contact details and your last job titles from the PDF, so that you type less. |
| **2. Searches** | Finds jobs for the titles and places you want, from the last 30 days or fewer. It shows the ones it can apply to. |
| **3. Scores** | With [an AI of your own](#connect-your-own-ai), says how well each job fits your resume, from 1 to 5. Without one, everything else works the same. |
| **4. You pick** | Select the jobs you want. |
| **5. Fills in the forms** | Writes what your resume and your details say into each company's form. What they do not say, it asks you. |
| **6. You read, and send** | You see every line, and change the answers that are wrong. Nothing is submitted until you approve. |
| **7. Keeps the answer** | For every application: what was sent, and whether the company's site confirmed it. One that failed says why. |

Two things to know. Some companies' sites save a draft while you review it. And you can switch the review off for a list of jobs: you then say yes once, to that list, and the forms go without you reading them. A few companies' forms cannot be shown first. AIHawk tells you which, and you choose.

---

## Install

**What you need:** an email address and your resume as a PDF. On [the website](https://aihawk.example) that is all.

For the terminal, on Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.ps1 | iex
```

On Linux and macOS:

```bash
curl -LsSf https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.sh | sh
```

The first start downloads about 70 MB and takes less than a minute; after that it opens in seconds. Nothing else needs installing first (on Linux, `curl`), and no browser opens to fill in the forms. The same line brings the newest version each time.

To keep the `aihawk` command on your computer, for scripts and coding agents, install it with [uv](https://docs.astral.sh/uv/):

```sh
uv tool install --python 3.14 "aihawk @ https://github.com/feder-cr/Jobs_Applier_AI_Agent/archive/refs/heads/main.tar.gz"
```

Later, `uv tool upgrade --reinstall aihawk` brings the newest version. You used an AIHawk that opened Firefox? [What changes for you](docs/configuration.md#coming-from-a-version-that-opened-a-browser).

<img alt="AIHawk in a terminal: a list of twenty jobs in Germany with their scores, two of them selected, and the keys at the foot. The companies are invented." src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/terminal-jobs.png" width="100%">

## From a script

```sh
aihawk login                               # a code comes to your email
aihawk resume Jane-Doe.pdf
aihawk jobs "Backend Engineer" --where Berlin --days 7
aihawk apply LISTING_ID                    # fills in the company's form, and sends nothing
aihawk review APPLICATION_ID               # read it
aihawk review APPLICATION_ID --send        # send it
```

Add `--json` and a program can read the answer. `--send` shows the form and asks you first; a program, which cannot be asked, names the form that was read with `--form REVIEW_ID`. An account that is new also needs your details (`aihawk profile`). Everything is in [Commands](docs/cli.md).

## From Claude, ChatGPT, Codex or Cursor

```sh
claude mcp add --transport http --scope user aihawk https://aihawk.example/mcp
claude mcp login aihawk
```

```sh
codex mcp add aihawk --url https://aihawk.example/mcp
```

The other apps, step by step: [Connect](docs/connect.md). Then say what you want:

> Use AIHawk to find backend jobs in Berlin from the last week, tell me which five fit my resume best and why, and prepare those applications.

They find, compare and prepare. No tool sends an application: you do that, on the form.

## Connect your own AI

Finding jobs and applying need no AI key. An AI of yours adds three things: it scores jobs against your resume, fits your resume to one job, and proposes answers to a company's questions. You decide on each proposal. AIHawk charges nothing for it.

| You have | How it works |
|---|---|
| **A Claude plan** | Inside Claude's own apps: [connect AIHawk to Claude](docs/connect.md#connect), and ask there. |
| **A ChatGPT plan** | In the terminal app, with OpenAI's Sign in with ChatGPT: press `e`, then Scores. This is new, and gives you the scores only. The sign-in stays on your computer. ChatGPT and Codex can also use AIHawk [as a tool](docs/connect.md#connect). |
| **An API key** | On the website, from OpenRouter, OrcaRouter, Anthropic or OpenAI. In the terminal, from OrcaRouter ([free sign-up](https://www.orcarouter.ai/ref/ref_accd17afb78fc95ac4d7), a referral link), for scores. They bill you for it. |

AIHawk never asks for your Claude or ChatGPT password, or for a token of theirs.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/website-review-dark.png">
  <img alt="Reading a filled form on the website, beside the list of what waits. Two questions, each with the hawk's eye beside it, wait for an answer. Under one of them is an answer that the person's AI suggests, what it is based on, and a button to use it. At the foot: Next question, and Don't send. People and companies are invented." src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/website-review-light.png" width="100%">
</picture>

## What it costs

| Price | What for |
|---|---|
| **$0** to look | Search jobs, read them and keep your search. |
| **$0** for 25 applications | Once per person, and without a card. They have no end date. |
| **$0.06** for each one after that | In packs of 100, 250 or 1,000. An application that fails is not charged, and neither is one you decide not to send. |

There is no subscription, and nothing renews by itself. You pay on the payment company's own page, and AIHawk never sees your card.

## What goes where

- Your resume, your details and your applications are kept by AIHawk, which fills in the companies' forms for you. The company gets its own form, as you read it, with the resume you chose. AIHawk's [terms](https://aihawk.example/terms) and [privacy policy](https://aihawk.example/privacy) say who runs it and who else handles your data.
- Companies write to an AIHawk address of your own, which goes into the forms in place of your private one. You read their mail in AIHawk, and get an email when one of them wrote. AIHawk never asks for access to your mailbox.
- Your own AI, if you connect one, gets your resume with the jobs it scores, and your details too with the questions it answers. On the website it starts when you ask. In the terminal app it scores each page of jobs you open.
- You can erase all of it yourself on the website, under Account. Companies keep what they already received. AIHawk keeps your email address, how many applications you used and what you bought, so that the free ones are given once and your packs stay yours.
- The terminal app tells its makers how it is used, without your name, your answers or the jobs: [what it sends](docs/configuration.md#what-aihawk-tells-its-makers).

This repository is open source, under the MIT license. The service that finds the jobs and sends the forms is not part of it: AIHawk uses it through its API. More in [Security](SECURITY.md).

## Run your own copy

The website is in [web/](web/README.md): Next.js, Bun and Postgres. One line starts it with invented people and jobs, to look around or to work on it. For the real thing it needs a database, a key for the API that finds the jobs and applies, and a key to send email with. `AIHAWK_API` points the terminal at your copy.

---

## Guides

Written by the AIHawk team:

- [How to auto-apply to jobs](https://autoapplytools.com/how-to-auto-apply-to-jobs/): what auto-apply tools do, and what to check before you let one send applications.
- [How to apply for jobs, step by step](https://jobhuntlab.com/how-to-apply-for-jobs/): from reading a posting to following up.
- [ATS-friendly resume template](https://atsresumeguide.com/ats-resume-template/): a plain resume layout that application systems read cleanly.
- [How to write a cover letter](https://coverletterdesk.com/how-to-write-a-cover-letter/): structure, length and what to include.
- [How to keep track of job applications](https://trackyourjobsearch.com/how-to-track-job-applications/): what to log for each application, so you know what was sent and when to follow up.

---

[Commands](docs/cli.md) · [Configuration](docs/configuration.md) · [Connect an app](docs/connect.md) · [The website's code](web/README.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=feder-cr/Jobs_Applier_AI_Agent&type=Date&theme=dark">
  <img alt="Star history of AIHawk" src="https://api.star-history.com/svg?repos=feder-cr/Jobs_Applier_AI_Agent&type=Date" width="100%">
</picture>
