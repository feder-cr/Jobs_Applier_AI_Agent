# Use AIHawk from Claude, ChatGPT, Codex or Cursor

AIHawk is an MCP server at `https://aihawk.example/mcp`. An app that speaks MCP can find jobs, score them against your resume and have applications filled in, on the plan you already pay for. The first time, it opens AIHawk in your browser: you sign in with your email and allow the app.

## Connect

**Claude** (web, desktop, phone). [Add the connector](https://claude.ai/customize/connectors?modal=add-custom-connector&connectorName=AIHawk&connectorUrl=https%3A%2F%2Faihawk.example%2Fmcp), press Add, then Connect. By hand: Customize, Connectors, Add custom connector, and the address above. The free plan takes one connector of this kind. On Team and Enterprise an owner adds it.

**Claude Code**

```sh
claude mcp add --transport http --scope user aihawk https://aihawk.example/mcp
claude mcp login aihawk        # over SSH: add --no-browser
```

**ChatGPT** (web). Open [chatgpt.com/plugins](https://chatgpt.com/plugins), press the plus and choose Add custom MCP server. Name it AIHawk, choose OAuth, paste the address, confirm, create it as a plugin and install it. Then write `@AIHawk` in a chat. OpenAI lists this for Business, Enterprise and Edu.

**Codex** (command line, desktop app, editor extension: they share one configuration)

```sh
codex mcp add aihawk --url https://aihawk.example/mcp
```

**Cursor.** Use the button at [aihawk.example/connect](https://aihawk.example/connect), or add this to `~/.cursor/mcp.json`:

```json
{ "mcpServers": { "aihawk": { "url": "https://aihawk.example/mcp" } } }
```

**Anything else.** Streamable HTTP with OAuth 2.1 and PKCE. The app registers itself, or names itself with a client ID metadata document.

Then say, for example: *Use AIHawk to score my 20 newest unscored jobs from 1 to 5 against my resume, and save the scores.*

This is AIHawk inside your other apps. For an AI that scores, tailors and drafts on the website itself, with a key or a computer of yours, open [Your AI](https://aihawk.example/ai).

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

## Your ChatGPT plan in the terminal

This is new. In [AIHawk's terminal app](../README.md#install), press `e`, then Scores, and sign in with ChatGPT: your plan then scores the jobs you look at. The sign-in is kept in `~/.aihawk/chatgpt.json` on your computer, readable by you alone. It goes to OpenAI and to nobody else, AIHawk included.

The same computer can lend your plan to the website while [`aihawk link`](cli.md#your-chatgpt-plan) runs there, once the website offers it. The website then sends a job, or a company's questions, with what your resume and details say, and gets the answer back. It never gets the sign-in. What the two say to each other is in [the link protocol](link-protocol.md).

## AI inside the website

The website can also score jobs, fit your resume and propose answers itself, with an API key of yours: OpenRouter, OrcaRouter, Anthropic or OpenAI. That is billed by them to you, apart from any Claude or ChatGPT plan. The key is checked, stored encrypted, and shown by its last four characters. You can delete it at any time.
