# Configuration

There is little to configure. Your details, your resume, what you look for and your applications are in your AIHawk account, so the [commands](cli.md), the website and your coding agent all show the same.

On this computer, AIHawk keeps these in its folder, `~/.aihawk` (on Windows, `%USERPROFILE%\.aihawk`):

| File | What it is |
|---|---|
| `bin/aihawk` | The program itself, where `run.sh` and `run.ps1` put it. |
| `account` | The key this computer signed in with. Only you can read it. Sign out with `aihawk logout`, and it is gone, here and at AIHawk. |
| `plan` | Which of your plans `aihawk link` uses on this computer: `chatgpt` or `claude`. `aihawk link --sign-out` deletes it. |
| `chatgpt.json` | Your sign-in to ChatGPT, if you link that plan. Only you can read it. It goes to OpenAI and to nobody else, AIHawk included. Sign out with `aihawk link --sign-out`, and it is ended at OpenAI too. |
| `link` | The key with which [`aihawk link`](cli.md#your-chatgpt-plan-or-claude-plan) takes work from the website. It opens nothing else in your account. Unlink this computer on the website, and it is worth nothing. |
| `applied.csv` | Every application and how it went, for a spreadsheet. AIHawk writes it again each time one changes. |
| `data/jobs.db` | What AIHawk remembers here: a copy of your applications, and the jobs an earlier version sent, so none is sent twice. |

AIHawk reads no setting from a file. An earlier version may have left others there, such as `data/resume.txt`, `data/errors.log` or `key`: nothing reads them, and you can delete them. In an `aihawk.yaml` no key does anything, but one that is not valid YAML is said.

## Environment variables

| Variable | What it does |
|---|---|
| `AIHAWK_KEY` | The key to your AIHawk account, in place of the one in `account`. |
| `AIHAWK_DRY_RUN` | Set to anything, it makes a trial: you can look at everything, and no application, approval, answer or purchase is sent. |
| `AIHAWK_API` | Another address for AIHawk's API, for someone who runs it themselves. `https`, or `http` on this computer. |
| `AIHAWK_COMMAND` | How you start AIHawk, for the messages that tell you what to run. `run.sh` and `run.ps1` set it, because they put no `aihawk` command on your PATH. |
| `NO_COLOR` | Set to anything, the commands print without color. |

## What AIHawk tells its makers

The program counts nothing and reports nothing: it talks to AIHawk's website for what you ask of it, and to OpenAI or your own Claude Code while `aihawk link` runs. The scripts that start it ask GitHub for the newest version.

Versions before 1.1 sent PostHog, a service that counts such things, how the app was used, without a name, an answer or a job. That ends with the first start of a newer one. `aihawk --version` says which you have.

## Coming from a version that opened a browser

Earlier versions read your resume with a paid AI, searched a list of jobs they downloaded, and filled in the forms in a browser on this computer. Now your resume, your details and your applications are kept in your AIHawk account, and AIHawk finds the jobs and fills in the forms for you, away from this computer. You are told so once, before anything is sent.

- You give your resume and your details once more, on the website or with `aihawk resume` and `aihawk profile`.
- The jobs you applied to are remembered in `data/jobs.db`, and `aihawk apply` does not send them again, under any of their links. The website and your AI app do not know of them.
- Nothing reads the jobs it downloaded any more, up to 2.6 GB. Delete `data/library`, `data/index` and `data/browser` in AIHawk's folder if they are still there.
- The browser's own folder, `browser-profile`, may still be signed in to your mail. Delete it too, unless you want to keep it.
