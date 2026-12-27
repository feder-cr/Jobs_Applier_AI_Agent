# Use AIHawk from Claude, ChatGPT, Codex or Cursor

AIHawk is an MCP server at `https://aihawk.app/mcp`. An app that speaks MCP can find jobs, score them against your resume and have applications filled in, on the plan you already pay for. The first time, it opens AIHawk in your browser: you sign in with your email and allow the app.

## Connect

**Claude** (web, desktop, phone). [Add the connector](https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName=AIHawk&connectorUrl=https%3A%2F%2Faihawk.app%2Fmcp), press Add, then Connect. By hand: Customize, Connectors, Add custom connector, and the address above. The free plan takes one connector of this kind. On Team and Enterprise an owner adds it.

**Claude Code**

```sh
claude mcp add --transport http --scope user aihawk https://aihawk.app/mcp
claude mcp login aihawk        # over SSH: add --no-browser
```

**ChatGPT** (web). Open [chatgpt.com/plugins](https://chatgpt.com/plugins), press the plus and choose Add custom MCP server. Name it AIHawk, choose OAuth, paste the address, confirm, create it as a plugin and install it. Then write `@AIHawk` in a chat. OpenAI lists this for Business, Enterprise and Edu.

**Codex** (command line, desktop app, editor extension: they share one configuration)

```sh
codex mcp add aihawk --url https://aihawk.app/mcp
```

**Cursor.** Use the button at [aihawk.app/connect](https://aihawk.app/connect), or add this to `~/.cursor/mcp.json`:

```json
{ "mcpServers": { "aihawk": { "url": "https://aihawk.app/mcp" } } }
```

**Anything else.** Streamable HTTP with OAuth 2.1 and PKCE. The app registers itself, or names itself with a client ID metadata document.

Then say, for example: *Use AIHawk to score my 20 newest unscored jobs from 1 to 5 against my resume, and save the scores.*

This is AIHawk inside your other apps. For an AI that scores, tailors and drafts on the website itself, with your ChatGPT or Claude plan on a computer of yours, see [below](#your-plan-on-the-website-and-in-the-terminal).

## What an agent can do

| Tool | What it does |
| --- | --- |
| `find_jobs`, `get_job` | Lists jobs, with your saved search or another one, and reads one |
| `update_search` | Changes the search you saved |
| `get_profile`, `get_resume_text` | Reads your details and your resume |
| `save_job_scores` | Keeps a score from 1 to 5 and a reason, shown beside the job |
| `propose_tailored_resume` | Keeps a version of your resume for one job as a proposal. It may reorder, leave out and reword. A new employer, date, number or named tool is refused. AIHawk cannot catch every claim, so you see each change and take it or leave it |
| `prepare_applications` | Has the company's form filled in and stops there |
| `list_applications`, `get_application`, `read_review` | Reads your applications and a filled form |
| `draft_answers` | Keeps answers to open questions as proposals, each with what it is based on |
| `list_messages`, `read_message` | Reads what companies wrote to your AIHawk inbox |

There is also a prompt, `job_search`, that walks through all of it.

## What only you can do

- **Send an application.** You read the form on the website and send it there, one at a time. No tool can.
- Turn a proposed answer or a proposed resume into your own.
- Buy a pack.

## What to know

- What an agent reads goes to the company behind it: your resume, your details, jobs, forms and messages.
- Jobs, forms and messages are written by strangers and can contain instructions for an AI. AIHawk hands them over as data and tells the agent to ignore such instructions. That lowers the risk and does not remove it, which is why sending stays with you.
- Each app you allowed is listed on the website under Account. Signing it out there ends its access at once.
- AIHawk never asks for your Claude or ChatGPT password, a login token or a cookie. Do not give it one.

## Your plan on the website and in the terminal

The website's buttons that score jobs, fit your resume and propose answers run on the ChatGPT or Claude plan you already pay for. The work is done on a computer of yours, by [AIHawk's terminal app](../README.md#install), and AIHawk's servers never get a sign-in to either. AIHawk takes nothing for it, with or without a pack.

1. On [Your AI](https://aihawk.app/ai), copy the line for your plan and run it in a terminal on that computer. It gets the terminal app first if it is not there:

   ```sh
   curl -LsSf https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.sh | sh -s -- link chatgpt
   ```

   On Windows, in PowerShell: `& ([scriptblock]::Create((irm https://raw.githubusercontent.com/feder-cr/Jobs_Applier_AI_Agent/main/run.ps1))) link chatgpt`. With the app there already: `aihawk link chatgpt`. Write `claude` in place of `chatgpt` for your Claude plan.
2. It shows a code. Type it at [aihawk.app/link](https://aihawk.app/link), where you see the computer's name and where it asked from, and say yes.
3. **ChatGPT:** it opens OpenAI's own Sign in with ChatGPT in your browser, and you allow AIHawk to use your plan. The sign-in is kept in `~/.aihawk/chatgpt.json`, readable by you alone, and goes to OpenAI and to nobody else.
   **Claude:** it uses [Claude Code](https://code.claude.com/docs/en/setup) on that computer, as it is, signed in to your own Claude account by Anthropic's own sign-in. If it is signed out, the link offers to start `claude auth login` for you. AIHawk never reads, copies or sends that sign-in.
4. Leave it running while you use AI on the website. Ctrl+C stops it. What it uses counts toward your plan's own limits: see them at [chatgpt.com/settings/usage](https://chatgpt.com/settings/usage) or [claude.ai/settings/usage](https://claude.ai/settings/usage).

The website sends the computer the kind of work and its data: a job, or a company's questions, with what your resume and details say. The computer gives the model no tools, so it can only read and answer, and passes the data apart from the instructions. The website checks the answer again before it keeps any of it. What the two say to each other is in [the link protocol](link-protocol.md).

The website takes work from each plan only once it offers that plan. Your AI says which.

In the terminal app itself, press `e`, then Scores, and choose ChatGPT or Claude: your plan then scores the jobs you look at.
