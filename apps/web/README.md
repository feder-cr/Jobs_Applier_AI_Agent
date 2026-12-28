# AIHawk's website

The website at [aihawk.app](https://aihawk.app): its pages, and the API and the MCP server that the pages, the terminal and AI apps share. It is one program in Rust, with [Dioxus](https://dioxuslabs.com) for the pages and Postgres behind it. It has its own accounts, email, balance and checkout. The jobs come from an API behind it, which also sends the applications.

## Work on it

You need [Rust](https://rustup.rs), on Linux or macOS (on Windows, in WSL). `dx`, Dioxus' tool, is fetched by itself on Linux with an x64 chip. Elsewhere the first line below says how to install it.

```sh
AIHAWK_FAKE=1 cargo xtask dev   # http://localhost:3012, with invented people, jobs and applications in memory
cargo xtask check               # format, lints and tests. The server's tests need a Postgres on this computer
cargo xtask                     # what else there is
```

With `AIHAWK_FAKE=1` you see the jobs as a visitor does, sign in with any address and the code `12345678`, and are Ada Rossi, with applications in every state. With an address that starts with `new` you are someone with nothing set up. [crates/invented](../../crates/invented/src/lib.rs) lists everything it plays along with. It works only in a build for development, and forgets everything when it ends.

## Run it

Put [the settings](#the-settings) in the environment, then:

```sh
cargo xtask migrate   # prepares the database, and brings it up to date after each update
cargo xtask build     # prints where the program is. The folder public beside it belongs to it
```

The program listens on `IP` and `PORT`. Something has to call `/api/cron/refresh` once a minute, with `CRON_SECRET` as its bearer token. `cargo xtask vercel` builds the same site for [Vercel](https://vercel.com/docs/build-output-api), with that call set up. In a build for production, it also brings the database up to date.

## The settings

A copy of the site needs the first four rows. Without the others it works, and leaves out what they are for.

| Setting | What it is |
| --- | --- |
| `DATABASE_URL`, `AIHAWK_SECRET` | Postgres, and the secret that seals what is kept there: `openssl rand -base64 32`. With another secret, what was sealed is lost |
| `SITE_URL` | Where the site is. Links in emails, the way back from the checkout and the sign-in of agents start with it |
| `TSENTA_API_KEY` | The key of the API that finds the jobs and applies. [Contributing](../../CONTRIBUTING.md#the-website-the-api-and-the-mcp-server) says where to get one |
| `EMAIL_API_KEY`, `EMAIL_FROM` | [Resend](https://resend.com)'s key, and the address AIHawk writes from. Without them a build for development prints each email in its console, and a site in production signs nobody in |
| `PAYMENTS_API_KEY`, `PAYMENTS_PRODUCT_ID`, `PAYMENTS_WEBHOOK_SECRET` | [Dodo Payments](https://dodopayments.com)' key, the product that packs are sold as (paid once, in dollars, at a price that is left open), and the secret of its webhook to `/api/payments`. Without them packs are not on sale |
| `LOGOS_CLIENT_ID` | [context.dev](https://context.dev/dashboard/logolink)'s public client ID, for the logos of companies. Without it a company shows with its first letters |
| `CRON_SECRET` | What the call of `/api/cron/refresh` has to bring. Without it applications move on, and mail comes in, only while someone looks |
| `CHATGPT_PLAN_LINK`, `CLAUDE_PLAN_LINK` | People link a computer whose ChatGPT or Claude plan does the AI work ([the link protocol](../../docs/link-protocol.md)). Both are on when left out, and `off` stops one |

## Where things are

- `src/route.rs`: every page with its address. `src/pages`: the pages. `src/data`: what they ask of the server.
- `src/server`: the addresses that terminals, apps and the payment company call, the sign-in cookie and the headers.
- [crates/ui](../../crates/ui): the parts every page is made of, the colors, and the hawk.
- [crates/contract](../../crates/contract): the shapes and calls that every client and the server share. Pages use nothing else of the server.
- [crates/server](../../crates/server): the API behind it all. [crates/store](../../crates/store): the database, with its tables in `migrations`, and what is sealed in it.
- [crates/rules](../../crates/rules): what holds without a screen or a server, such as when a form is complete, and what a person's own AI is asked to do (`tasks.json`).
- [crates/matching](../../crates/matching): how well a job fits a resume, by plain rules and without AI.
- [crates/resume](../../crates/resume) reads and checks resumes, and [crates/paper](../../crates/paper) draws them as a PDF.

## Add a page

1. Write it in `src/pages`, out of the parts in `crates/ui`, and give it an address in `src/route.rs`. Under `Frame` it has the menu around it and is for someone signed in. Jobs is the one page there that is for everyone: `/` opens it, and it leaves out what needs an account.
2. What it reads and changes goes in `src/data`: a function of the server that calls the contract. Its address stays and its types only grow, because an app on a phone is older than the site. What a visitor's resume says goes in the body of a `POST`, and never in an address, a log or a cookie. Only the search made of its titles and its place is in an address, as every search is.
3. A page that loads several things at once begins all of them, and waits for each with `waited` or `come` of `src/load.rs`. Otherwise the server can wait for ever.
4. Work of the person's own AI goes on after the page is left. It is started and followed as in `src/data/ai.rs`.

## How it looks and talks

One screen: the side with the hawk, a list, and at the right of it what is open. A new page keeps to that, with nothing on it that nobody asked for. Small screens come first: every page works from 320 pixels, by touch and by keyboard. The colors are in `crates/ui/assets/aihawk.css` and there are no others. The site is light whatever a computer is set to, and dark mode is a switch for someone signed in. Yellow is what waits for the person, and the one thing to press. The hawk never says anything that is not in words on the page too, and keeps still for people who asked their computer for less motion.

In plain, short sentences: what happened, and what to do now. No dashes that join sentences, no exclamation marks, and no promise that nobody can keep. `cargo xtask check` holds the pages to that.

Nothing is submitted for a person before their yes, and the page says what the yes is for. Keep it that way in every new page.

## The content policy

Each page has a policy with a nonce of its own (`src/server/headers.rs`). It takes scripts, styles, fonts and pictures only from this site, and the logos of companies from context.dev. Nothing goes in a frame, and this site goes in no one's. Styles are classes: a browser drops a `style` attribute that the server drew.
