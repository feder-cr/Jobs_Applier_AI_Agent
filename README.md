<div align="center">

<h1>AIHawk</h1>

<h3>The AI job application bot. It finds jobs that fit your resume and fills in the applications. You check them and press send.</h3>

<b><a href="https://aihawk.app">Try it at aihawk.app</a></b><br>
You can look at jobs without an account, and your first 25 applications are free.

<p><picture>
  <source media="(max-width: 767px)" srcset="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/aihawk-phone-light.gif">
  <img alt="A short film of AIHawk's website. In a list of jobs for Backend Engineer in Berlin and Amsterdam, one is opened, and its application is prepared with one button. The company's form comes back filled in, with one question left, about the notice period. The person picks an answer and presses Send application. The hawk flies off with the form, and the page says that it is sent and confirmed. The person and the companies are invented." src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/aihawk-light.gif" width="100%">
</picture></p>

<a href="https://tsenta.com"><img alt="Tsenta, the API behind AIHawk's jobs and applications (sponsored)" src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/sponsor-tsenta.webp" width="560"></a>

<a href="https://decodo.com/deals/residential-offer?utm_medium=affiliate&utm_source=Federico+Elia&promoter_id=15854270&fpr=7859773"><img alt="Decodo residential proxies, free trial (sponsored)" src="https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/assets/decodo-residential-proxies-trial.png" width="560"></a>

<sub>Sponsored by <a href="https://tsenta.com">Tsenta, the AI agent that applies to jobs for you</a>, and <a href="https://decodo.com/deals/residential-offer?utm_medium=affiliate&utm_source=Federico+Elia&promoter_id=15854270&fpr=7859773">Decodo</a>.<br>AIHawk runs on Tsenta's <a href="https://tsenta.com/developers">job application API</a>.</sub>

<sub>FEATURED IN</sub><br>
<a href="https://www.businessinsider.com/aihawk-applies-jobs-for-you-linkedin-risks-inaccuracies-mistakes-2024-11"><b>Business Insider</b></a> ·
<a href="https://techcrunch.com/2024/10/10/a-reporter-used-ai-to-apply-to-2843-jobs/"><b>TechCrunch</b></a> ·
<a href="https://www.semafor.com/article/09/12/2024/linkedins-have-nots-and-have-bots"><b>Semafor</b></a> ·
<a href="https://www.wired.it/article/aihawk-come-automatizzare-ricerca-lavoro/"><b>Wired</b></a> ·
<a href="https://www.theverge.com/2024/10/10/24266898/ai-is-enabling-job-seekers-to-think-like-spammers"><b>The Verge</b></a> ·
<a href="https://www.vanityfair.it/article/intelligenza-artificiale-candidature-di-lavoro"><b>Vanity Fair</b></a> ·
<a href="https://www.404media.co/i-applied-to-2-843-roles-the-rise-of-ai-powered-job-application-bots/"><b>404 Media</b></a>

</div>

## How it works

1. **Add your resume.** AIHawk shows you open jobs, and how well each one fits you.
2. **Pick the jobs you like.** AIHawk fills in each company's application form for you. If your resume doesn't answer a question, it asks you.
3. **Check and send.** Read the form, change what you like, and press send. AIHawk then tells you whether the company's site confirmed it.

Nothing is submitted until you say yes, though some companies' sites save a draft while you read. In a hurry? You can say yes to a whole list of jobs at once.

## Get started

### In your browser

Go to **[aihawk.app](https://aihawk.app)**. There is nothing to install, and it works on your phone too.

<a id="install"></a>

### In your terminal

This line installs AIHawk and starts it. On Linux and macOS:

```bash
curl -LsSf https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.ps1 | iex
```

Next: [set up the `aihawk` command and see what it can do](docs/cli.md).

Did you use the old AIHawk, which opened a browser? [See what changed](docs/configuration.md#coming-from-a-version-that-opened-a-browser).

### In Claude, ChatGPT, Codex or Cursor

[Connect AIHawk](docs/connect.md) as an MCP server, then just ask:

> Use AIHawk to find backend jobs in Berlin, tell me which five fit me best, and prepare those applications.

It gets the applications ready. You read them and send them on the website.

## What it costs

- **Looking at jobs:** free.
- **Your first 25 applications:** free, and no card needed.
- **After that:** $0.06 each, in packs of 100 ($6), 250 ($15) or 1,000 ($60).

There is no subscription. You don't pay for an application that fails, or for one you decide not to send.

**Have a ChatGPT or Claude plan?** It can also judge each job for you, fit your resume to it and suggest answers, through a small program on your computer. We charge nothing for that. [How to link your plan](docs/connect.md#your-plan-on-the-website).

## Your data

- **Without an account,** your resume is read to find jobs that fit, and not kept.
- **With an account,** we keep your resume, your details and your applications, so that AIHawk can apply for you. You can erase them at any time. Companies keep what they already received.
- **We never ask for access to your mailbox.** Companies write to an AIHawk address made for you, and you read their mail in AIHawk.

The [terms](https://aihawk.app/terms) and the [privacy policy](https://aihawk.app/privacy) say who runs AIHawk and who handles your data. More in [Security](SECURITY.md).

## For developers

AIHawk is written in Rust, and it is open source under the [MIT license](LICENSE). The service that finds the jobs and sends the applications is not in this repository: AIHawk uses it through an API.

With [Rust](https://rustup.rs) on Linux, macOS or WSL, this starts the website on your computer, with invented jobs:

```sh
AIHAWK_FAKE=1 cargo xtask dev
```

[Contributing](CONTRIBUTING.md) · [How the website is built](apps/web/README.md) · [How jobs are matched to a resume](crates/matching/README.md) · [Changelog](CHANGELOG.md)

## Guides from the AIHawk team

- [How to auto-apply to jobs](https://autoapplytools.com/how-to-auto-apply-to-jobs/)
- [How to apply for jobs, step by step](https://jobhuntlab.com/how-to-apply-for-jobs/)
- [ATS-friendly resume template](https://atsresumeguide.com/ats-resume-template/)
- [How to write a cover letter](https://coverletterdesk.com/how-to-write-a-cover-letter/)
- [How to keep track of job applications](https://trackyourjobsearch.com/how-to-track-job-applications/)

<img alt="Star history of AIHawk" src="https://api.star-history.com/svg?repos=feder-cr/Jobs_Applier_AI_Agent&type=Date" width="100%">
