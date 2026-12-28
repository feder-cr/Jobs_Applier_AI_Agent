# Contributing

AIHawk is in Rust: a website with the API and the MCP server that everything uses (`apps/web`), and a program for the terminal (`apps/terminal`). What they share is in `crates`. You can work on either without an account or a key.

Useful contributions: a screen that is hard to understand, a wrong or missing word, a bug with the steps that show it, a client that does not connect, a title or a skill that the matching of jobs does not know. For something larger, ask in [Discussions](https://github.com/feder-cr/Jobs_Applier_AI_Agent/discussions) before you build it.

## Set up

You need [Rust](https://rustup.rs): the version comes from `rust-toolchain.toml` by itself.

```sh
git clone https://github.com/feder-cr/Jobs_Applier_AI_Agent
cd Jobs_Applier_AI_Agent
cargo xtask           # what it can do
cargo xtask check     # what has to hold before a change goes in: format, lints and tests
```

The tests need no account and no key: the API that applies, the email, the payments and the AI providers are played by the tests. Those of the server make a database of their own on a Postgres on your computer and drop it after. Theirs is `postgres://127.0.0.1:5432/postgres`; name another in `TEST_DATABASE_URL`. `cargo test -p aihawk` runs those of the terminal alone, which need no database.

## The terminal program

```sh
cargo run -p aihawk -- --help
```

From your clone it works with your real account. Set `AIHAWK_DRY_RUN=1` while you try things: you can read everything, and nothing is applied to, approved, answered or bought. AIHawk keeps its files in `~/.aihawk` (on Windows, `%USERPROFILE%\.aihawk`).

What is printed has to read well in a terminal of 80 columns, and to a program that reads it: [Commands](docs/cli.md) says what a script can rely on.

`run.sh` and `run.ps1` fetch the newest release and start it. Every change of the program that reaches `main` becomes one, by `.github/workflows/release.yml`. `pyproject.toml` is there for those who installed AIHawk with uv when it was in Python, and holds none.

## The website, the API and the MCP server

```sh
AIHAWK_FAKE=1 cargo xtask dev   # http://localhost:3012
```

That needs Linux or macOS (on Windows, WSL). The pages then show invented people, jobs and applications, in every state there is, without a database or an account. The terminal and agents need the real server, which [apps/web/README.md](apps/web/README.md) says how to set up, with a Tsenta key from [its developer page](https://platform.tsenta.com/developer/keys), along with where things are and how to add a page.

## What both share

- `crates/contract` has the shapes of the API, for the pages, the server and the terminal.
- `crates/rules/src/tasks.json` is what a person's own AI is asked to do. The website and the terminal have the same file.
- `crates/matching` says how well a job fits a resume, by plain rules. Its words are text files in `crates/matching/src/words`, and its [README](crates/matching/README.md) says how to add one.
- The [commands](docs/cli.md), the [settings](docs/configuration.md) and the tools in [Connect](docs/connect.md) are held to the code by tests.

## What CI runs

`.github/workflows/rust.yml` runs on every push to `main` and on every pull request.

- **format, lints and tests**, on Ubuntu with a Postgres: `cargo xtask check`.
- **the site as it is deployed**, on Ubuntu: `cargo xtask vercel`, then `cargo xtask size`, which fails when a browser would have to download too much, and a test of the built site.
- **gate** is green when both are, and `main` takes nothing without it. A pull request that changes only `.md` files, or pictures in `assets`, runs neither, and its gate is green at once.

## Before you open a pull request

- Run `cargo xtask check`.
- Keep one change to one purpose. Say in the description what you tried and what you saw. For a screen or a page, add a picture.
- Add a test that fails without your change, and a line at the top of [CHANGELOG.md](CHANGELOG.md) when someone who uses AIHawk notices the change.

## What not to send

- Anything that weakens what the person controls: a change that sends an application, answers a company or buys something without their yes, that gives an agent a tool to do so, or that lets the text of a posting, a form or a message steer an AI.
- Anything that asks for, stores or passes on a Claude or ChatGPT password, cookie or login token. A Claude plan is used inside Claude's own apps, and a ChatGPT sign-in stays on the person's computer.
- Real personal data in fixtures or examples: no real CVs, names, e-mail addresses, phone numbers or screenshots of someone's application. Invent the data, companies too.

Use the issue templates for bugs. For a security problem, do not open an issue: follow [SECURITY.md](SECURITY.md). Questions go to [Discussions](https://github.com/feder-cr/Jobs_Applier_AI_Agent/discussions).

## License

By contributing you agree that your change is released under the [MIT license](LICENSE).
