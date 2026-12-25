# Contributing

AIHawk has two halves: a terminal app in Python (`src/aihawk`), and a website in TypeScript with the API and the MCP server that everything uses (`web/`). You can work on either half alone, and neither needs an account or a key.

Useful contributions: a screen that is hard to understand, a wrong or missing word, a bug with the steps that show it, a client that does not connect. For something larger, ask in [Discussions](https://github.com/feder-cr/Jobs_Applier_AI_Agent/discussions) before you build it.

## The terminal app

You need Python 3.11 or newer.

```sh
git clone https://github.com/feder-cr/Jobs_Applier_AI_Agent
cd Jobs_Applier_AI_Agent
python -m venv .venv
. .venv/bin/activate        # Windows: .venv\Scripts\activate
pip install -e ".[dev]"
aihawk --help
ruff check .
pytest
```

The tests need no account, no key and no network: AIHawk's API and OpenAI are played by `tests/fake_api.py` and `tests/fake_openai.py`, and a test that reaches for the network fails. Ruff runs its default rules, with the settings in `pyproject.toml`.

`aihawk` from your clone works with your real account. Set `AIHAWK_DRY_RUN=1` while you try things: you can read everything, and nothing is applied to, approved, answered or bought. AIHawk keeps its files in `~/.aihawk` (on Windows, `%USERPROFILE%\.aihawk`).

A screen has to work in a terminal of 80 columns and by keyboard alone.

## The website, the API and the MCP server

You need [Bun](https://bun.sh).

```sh
cd web
bun install
AIHAWK_FAKE=1 bun run dev   # http://localhost:3012
bun run check               # lint, types and tests
```

With `AIHAWK_FAKE=1` the pages show invented people, jobs and applications, in every state there is, without a database or an account. The terminal app and agents need the real server, which [web/README.md](web/README.md) says how to set up, with a Tsenta key from [its developer page](https://platform.tsenta.com/developer/keys), along with the parts pages are made of, how to add one, and how the site talks.

The tests of the server make a database of their own on a Postgres on your computer and drop it after. Theirs is `postgres://127.0.0.1:5432/postgres`; name another in `TEST_DATABASE_URL`. The API that applies, the email, the payments and the AI providers are always played by the tests.

## What both halves share

- `web/src/contract/schema.ts` has the shapes of the API. The terminal's own are in `src/aihawk/shapes.py`: change both.
- `web/src/ai-tasks/tasks.json` is what a person's own AI is asked to do. `src/aihawk/tasks.json` is the program's copy, and a test compares them.
- The [commands](docs/cli.md), the [settings](docs/configuration.md) and every link in the documentation are held to the code by tests.

## What CI runs

The workflow is `.github/workflows/tests.yml`. It runs on every push to `main` and on every pull request.

- **lint and unit tests**, on Ubuntu, Windows and macOS, Python 3.11 and 3.12: `pip install -e ".[dev]"`, then `ruff check .`, then `pytest`.
- **the website**, on Ubuntu with a Postgres: `bun install --frozen-lockfile`, then `bun run check`, then `bun run build`.
- **gate**: passes only if both pass.

The other workflow, `.github/workflows/posthog-dashboard.yml`, is run by hand and makes the maintainer's dashboard.

## Before you open a pull request

- Run the checks of the half you changed.
- Keep one change to one purpose. Say in the description what you tried and what you saw. For a screen or a page, add a picture.
- Add a test that fails without your change, and a line at the top of [CHANGELOG.md](CHANGELOG.md) when someone who uses AIHawk notices the change.

## What not to send

- Anything that weakens what the person controls: a change that sends an application, answers a company or buys something without their yes, that gives an agent a tool to do so, or that lets the text of a posting, a form or a message steer an AI.
- Anything that asks for, stores or passes on a Claude or ChatGPT password, cookie or login token. A Claude plan is used inside Claude's own apps, and a ChatGPT sign-in stays on the person's computer.
- Real personal data in fixtures or examples: no real CVs, names, e-mail addresses, phone numbers or screenshots of someone's application. Invent the data, companies too.

Use the issue templates for bugs. For a security problem, do not open an issue: follow [SECURITY.md](SECURITY.md). Questions go to [Discussions](https://github.com/feder-cr/Jobs_Applier_AI_Agent/discussions).

## License

By contributing you agree that your change is released under the [MIT license](LICENSE).
