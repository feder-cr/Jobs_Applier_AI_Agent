# Running AIHawk with Google Gemini (Free Tier) on Windows

This guide walks you through setting up and running **Jobs_Applier_AI_Agent (AIHawk)** on Windows PowerShell using Google's **free-tier Gemini API**—with no local GPU, no Ollama, and no paid API billing required.

---

## 1. Prerequisites

- **Windows 10 or 11**
- **Python 3.11 or 3.12** ([python.org](https://www.python.org/downloads/))
- **Git** (optional, if cloning the repository)

Verify Python in PowerShell:

```powershell
python --version
```

---

## 2. Create and Activate a Virtual Environment

Open **PowerShell** in the project folder (`Jobs_Applier_AI_Agent`) and run:

```powershell
# Create a virtual environment named .venv
python -m venv .venv

# Activate it
.\.venv\Scripts\Activate.ps1
```

> **Note:** If PowerShell blocks script execution (`cannot be loaded because running scripts is disabled`), allow local scripts for your user once:
> ```powershell
> Set-ExecutionPolicy -ExecutionPolicy RemoteSigned -Scope CurrentUser
> ```
> Then run `.\.venv\Scripts\Activate.ps1` again.

---

## 3. Install Dependencies

With `(.venv)` active, install AIHawk and its dependencies:

```powershell
python -m pip install --upgrade pip
pip install -e .
```

To also install developer/test tools (`pytest`, `ruff`):

```powershell
pip install -e ".[dev]"
```

---

## 4. Create a Free Google Gemini API Key

1. Open [Google AI Studio API Keys](https://aistudio.google.com/apikey).
2. Sign in with your Google account.
3. Click **Create API key** and copy the key (it starts with `AIza...`).
4. Do **not** enable paid billing if you only want to use the free tier.

> **Security tip:** Never commit your API key to Git or share it in logs. AIHawk masks keys in `errors.log` and never passes `GEMINI_API_KEY` to browser subprocesses.

---

## 5. Set Environment Variables in PowerShell

Set your Gemini API key in the current PowerShell session:

```powershell
$env:GEMINI_API_KEY = "AIza_YOUR_KEY_HERE"
```

To persist it across future PowerShell windows for your user account:

```powershell
[Environment]::SetEnvironmentVariable("GEMINI_API_KEY", "AIza_YOUR_KEY_HERE", "User")
```

(Restart PowerShell after using `SetEnvironmentVariable`.)

---

## 6. Select an Available Free-Tier Model

By default, AIHawk uses **`gemini-3.6-flash`** for form filling, resume parsing, and job scoring. It supports text, images/screenshots, structured JSON output, and tool calling on Google's free tier.

If you want to use a different free-tier Gemini model (for example `gemini-3.8-flash` or `gemini-3.5-flash-lite`), edit `~/.aihawk/aihawk.yaml` (i.e. `C:\Users\<YourUser>\.aihawk\aihawk.yaml`):

```yaml
model: gemini-3.6-flash
quick_model: gemini-3.6-flash
decision_model: gemini-3.6-flash
scoring_batch_size: 10
```

- `scoring_batch_size: 10` keeps each job-scoring request small and within free-tier limits. You can lower it to `5` if you hit context or rate limits.

---

## 7. Test the Gemini API Connection

Before starting AIHawk, verify that your key and model work:

```powershell
python test_gemini.py
```

You can also test a specific model name:

```powershell
python test_gemini.py gemini-3.8-flash
```

The script checks:
1. `GEMINI_API_KEY` is present (without printing its value)
2. Model availability via `/models`
3. Basic text generation
4. Structured JSON output
5. Tool/function calling

---

## 8. Run in Dry-Run Mode (Recommended First)

Dry-run mode fills out job application forms and finds the submit button **without actually submitting** any applications. It also writes a step-by-step `trace.log` in `~/.aihawk/data/`.

Enable dry-run mode in PowerShell:

```powershell
$env:AIHAWK_DRY_RUN = "1"
```

To disable dry-run mode later when you are ready to submit real applications:

```powershell
Remove-Item Env:AIHAWK_DRY_RUN -ErrorAction SilentlyContinue
```

---

## 9. Start AIHawk, Upload a Resume, and Configure Preferences

Start AIHawk (with `(.venv)` activated):

```powershell
aihawk
```

Or pass your resume file directly:

```powershell
aihawk "C:\path\to\your\resume.pdf"
```

Inside the terminal UI:
1. **API Key:** If `GEMINI_API_KEY` is already set in PowerShell, AIHawk uses it automatically. Otherwise, press `k` or follow the prompt to paste it.
2. **Upload Resume:** Press `r` (or pass the path on startup) to load a `.pdf`, `.docx`, or `.txt`/`.md` resume. AIHawk extracts your skills, target roles, and contact details.
3. **Configure Preferences:** Press `e` to open **Settings**, where you can edit:
   - **Where** (`locations`)
   - **Leave out** (`exclude` title keywords)
   - **Posted within (days)** (`max_age_days`)
   - **Your answers** (email, phone, work authorization, etc.)
   - **Your mail** (Gmail/Outlook for verification codes)
4. **Score & Apply:** Browse the ranked jobs, use `Space` to select jobs, and `Enter` to run (in dry-run mode while `$env:AIHAWK_DRY_RUN = "1"`).

---

## 10. Troubleshooting Common Errors

| Error / Symptom | Cause | Fix |
|---|---|---|
| `GEMINI_API_KEY` not set / refused (401 or `API_KEY_INVALID`) | Missing, mistyped, or revoked API key | Create/copy a fresh key at [aistudio.google.com/apikey](https://aistudio.google.com/apikey) and set `$env:GEMINI_API_KEY`. |
| Model not found (404) | Configured model name is unavailable or deprecated | Run `python test_gemini.py` to see available Flash models and update `aihawk.yaml`. |
| Rate limit (429) | Too many requests per minute on free tier | Wait ~60 seconds. AIHawk automatically retries with exponential backoff and honours `Retry-After`. Lower `scoring_batch_size` (e.g. `5`) if needed. |
| Free quota exhausted (429) | Daily free-tier request/token limit reached | AIHawk stops gracefully instead of looping. Wait until daily quota resets (midnight Pacific Time) or check [aistudio.google.com](https://aistudio.google.com/). |
| `aihawk` command not found | Virtual environment not activated | Run `.\.venv\Scripts\Activate.ps1` first, or run `.\.venv\Scripts\aihawk.exe`. |
| Browser fails to open | First-time Playwright engine download or missing Firefox deps | Wait for the first-time ~270 MB browser download to finish, or check `~/.aihawk/data/browser/server.log`. |
