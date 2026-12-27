# AIHawk's website

The website at [aihawk.app](https://aihawk.app): its pages, and the API that the pages, the terminal and AI apps share. It has its own accounts, email, balance and checkout. The jobs come from an API behind it, which also sends the applications.

## Work on it

You need [Bun](https://bun.sh).

```sh
bun install
AIHAWK_FAKE=1 bun run dev   # http://localhost:3012, with invented people, jobs and applications in memory
bun run check               # lint, types and tests. The server's tests need a Postgres on this machine
```

With the real server behind the pages, copy `.env.example` to `.env.local`, fill in [the settings](#the-settings), and run `bun run migrate` and `bun run dev`.

### The invented backend

`AIHAWK_FAKE=1` works only in development. It is `src/site/fake`, and it plays along with these:

| What you do                                                     | What happens                                               |
| --------------------------------------------------------------- | ---------------------------------------------------------- |
| Sign in with the code `12345678`                                | You are Ada Rossi, with applications in every state        |
| Sign in with an address that starts with `new`                  | You are someone with nothing set up                        |
| Sign in with one that starts with `buyer`                       | You are Ada with two packs, one of them partly refunded    |
| Sign in with one that starts with `nopacks`                     | One application is left, on a site that sells no packs     |
| Use the code `00000000`, or any other                           | It has expired, or it is wrong and one try fewer is left   |
| Sign in as `many@` anything                                     | Too many codes were asked for                              |
| Look for jobs in Atlantis or Narnia                             | The place is not known                                     |
| Approve the form of Tessera                                     | The company changed its form, once                         |
| Approve the form of Oakline                                     | It does not say whether it went, and is looked up          |
| Type letters as a salary                                        | The company's form does not take the answer                |
| Prepare a job at Fennel, Quill and Post or Ostrava Works        | It cannot be reviewed, is closed, or should be tried later |
| Pay for a pack                                                  | It is paid after a few seconds                             |
| Open `/resume/for/lst_005`                                      | Ada's AI has proposed a resume for that job                |
| Write a name in Chinese on the resume                           | No template can print it, and the page names the letters   |
| Ask an AI for something without a resume                        | It says that there is none, with the way to add one        |
| Sign in with any address that does not start with `new`         | Ada's laptop works with ChatGPT, the desktop with Claude   |
| Start it with `CHATGPT_PLAN_LINK=off` or `CLAUDE_PLAN_LINK=off` | That plan is switched off on the site                      |

Everything is forgotten when the server restarts. `/oauth/authorize` and `/link` answer programs, so they need the real server.

## Where things are

- `src/contract`: the shapes and calls every client shares. Pages use nothing else of the server.
- `src/app`: the pages. Those of someone signed in are under `(app)`, with the menus around them. `data` has the reads a page makes later, for lists and polling.
- `src/ui`: what pages are built of, listed below.
- `src/site`: what the pages do. `actions` has every change, `session.ts` who is signed in, and files such as `review-form.ts` and `saver.ts` the rules of a screen, apart from its looks and with tests.
- `src/ai-tasks`: what a person's own AI is asked to do, also for the terminal, and the links to other apps. More in [connect](../docs/connect.md) and [link-protocol](../docs/link-protocol.md).
- `src/server`: the API behind it all, [described below](#the-server). `db`: its tables.

## The settings

`.env.example` has them all. A copy of the site needs the first four rows, and works without the last three.

| Setting                                                              | What it is                                                                                                                                                                    |
| -------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `DATABASE_URL`, `AIHAWK_SECRET`                                      | Postgres, and the secret that seals what is kept there. With another secret, what was sealed is lost                                                                          |
| `SITE_URL`                                                           | Where the site is. Links in emails, the way back from the checkout and the sign-in of agents start with it                                                                    |
| `TSENTA_API_KEY`                                                     | The key of the API that finds the jobs and applies. Make one at [platform.tsenta.com](https://platform.tsenta.com/developer/keys)                                             |
| `EMAIL_API_KEY`, `EMAIL_FROM`                                        | [Resend](https://resend.com)'s key, and the address AIHawk writes from. Without them `bun run dev` prints each email in its console, and a site in production signs nobody in |
| `PAYMENTS_API_KEY`, `PAYMENTS_PRODUCT_ID`, `PAYMENTS_WEBHOOK_SECRET` | [Dodo Payments](https://dodopayments.com)' key, the product that packs are sold as, and the secret of its webhook to `/api/payments`. Without them packs are not on sale      |
| `LOGOS_CLIENT_ID`                                                    | [context.dev](https://context.dev/dashboard/logolink)'s public client ID, for the logos of companies. Without it a company shows with its first letters                       |
| `CRON_SECRET`                                                        | What the call of `/api/cron/refresh`, once a minute, has to bring. Without it applications move on, and mail comes in, only while someone looks                               |
| `CHATGPT_PLAN_LINK`, `CLAUDE_PLAN_LINK`                              | People link a computer whose ChatGPT or Claude plan does the AI work ([the link protocol](../docs/link-protocol.md)). Both are on when left out, and `off` stops one          |

## The server

- **One key.** Everyone is a member of AIHawk's one account at the API, by the id of their row in `people`. One folder in `src/server` talks to it. A refusal of that account is never the person's fault: it goes to the log, and they read that AIHawk cannot do this right now.
- **Sign-in.** AIHawk emails eight digits and keeps a hash of them. They work once, for ten minutes and five tries. `limits.ts` has how many codes, new people, searches and applications there can be, for one person and for a network.
- **The balance.** An application is taken from it in the transaction that writes the application down, and given back once if it fails or is not sent. The 25 free ones go first.
- **Packs.** Only `settle` in `purchases.ts` writes down what was paid, and it asks the payment company. The webhook wakes it, and so does someone who looks at a purchase that is still pending. Neither is believed. The refresh asks about the ones nobody looked at, less and less often, for four days.
- **Mail.** Everyone gets an address for companies to write to with their first application. The mail of all people is read in one go. Then the refresh emails each person a company wrote to, once in half an hour at most, and tries again when that email did not go.
- **Logos.** The browser asks [context.dev](https://docs.context.dev/brand/logo-link) for a company's logo by its web address, which is how that service wants to be used. It is the only other site a page takes anything from (`site/headers.ts`), and it learns that the request comes from this site, not which job it is for.
- **Searches.** A page of jobs, and a job, is kept for ten minutes for everyone who asks for the same, because the account has only so many searches a minute. What is not kept yet counts against the person who asks. Nothing kept says who asked.

## Add a page

1. Make `src/app/(app)/<name>/page.tsx`. Start with `const me = await requirePerson()`, which sends someone signed out to sign in and back here, then read through `me`. Wrap a read that may fail in `attempt()` and show `<Trouble>` for a refusal.
2. Add its line to `PLACES` in `src/ui/nav.ts`. That puts it in every menu.
3. Put a change in `src/site/actions`, through `actAsPerson(schema, input, work)`. It refuses requests from other sites, checks the input, and turns an error into words. Call it from the page with `useAct()`, which never throws.
4. A page that starts work of the person's own AI needs `export const maxDuration = 300`: the work goes on after the answer.
5. Loading, not found and unexpected errors have pages already. Add a `loading.tsx` only where the general one would jump.

## The parts

| Part                                                                                                      | For                                                                                                                |
| --------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `Shell` (`shell`)                                                                                         | What is around every page: the side with the hawk and the places, or a bar and four tabs on a phone                |
| `Page`, `Top`, `Part`, `Count` (`heading`)                                                                | The frame of a page, its first line, its sections, and a number that is the title                                  |
| `Button`, `ButtonLink` (`button`)                                                                         | `look` is `main` (one for each view), `quiet` or `danger`. `busy` shows that it works                              |
| `Field`, `TextInput`, `TextArea`, `Select`, `Checkbox`, `Radio`, `Tick`, `Switch`, `FieldError` (`field`) | Form controls. `Field` ties the label, the hint and the error to the control                                       |
| `Chip`, `ChipsInput` (`chips`)                                                                            | Several short answers in one box                                                                                   |
| `Dialog` (`dialog`)                                                                                       | A question in the middle of a screen, and a sheet from the bottom on a phone                                       |
| `Fold` (`fold`)                                                                                           | One line that opens in place, and stays open until the person closes it                                            |
| `useSay` (`toast`)                                                                                        | One line that something was done                                                                                   |
| `Empty`, `Trouble`, `Notice`, `Waiting` (`empty`), `Message` (`message`), `Broken` (`broken`)             | Nothing here, it did not work, take note, still loading, a page that says one thing, and an unexpected error       |
| `Status`, `Mark`, `ScoreBar` (`status`)                                                                   | The state of an application in words, its sign alone, and how well a job fits                                      |
| `Mascot`, `HawkHears`, `tellHawk` (`mascot`)                                                              | The hawk. See below                                                                                                |
| `Thread` (`thread`)                                                                                       | The line that ties what was picked to the button that acts on it                                                   |
| `Table` (`table`)                                                                                         | A table that also fits a phone                                                                                     |
| `Kbd`, `KeyLine`, `useKeys` (`keys`)                                                                      | Keyboard hints, the list of them behind "Keys" at the side, and the keys themselves. They rest while someone types |
| `Command`, `CopyButton` (`copy`)                                                                          | Something to paste elsewhere                                                                                       |
| `Prose`, `withLinks` (`prose`)                                                                            | Text a company wrote. It is never put in as HTML                                                                   |
| `When`, `At` (`when`)                                                                                     | "3 min ago", and a date in the time zone of the reader                                                             |
| `Live` (`live`)                                                                                           | Asks for the page again while something on it is moving                                                            |
| `Sheet`, `AnswerControl` (`review`)                                                                       | A company's form, and the right control for each kind of question                                                  |
| `DetailsForm`, `SearchForm`, `ResumeCard` (`profile`)                                                     | The parts of a profile. Setting up asks for the resume and the details with the same ones                          |
| `ResumeDesk`, `ResumeForm`, `TemplateChoice`, `PaperChoice`, `PreviewPane`, `Changes` (`resume`)          | Writing a resume beside its PDF, and choosing which changes to keep                                                |
| `useAutosave`                                                                                             | Saving what someone writes as they write it                                                                        |
| `useAiWork`, `useWhenDone` (`ai-tasks`)                                                                   | Starts work of the person's own AI, follows it on every page, and says when it is done                             |
| `HandOff`, `AiTrouble` (`ai-parts`)                                                                       | Words to take to Claude, and what went wrong with an AI, with the way to mend it                                   |
| `Alone`, `Rules` (`alone`)                                                                                | A page with one thing to do on it, and what an app may do beside what it never can                                 |
| `Hawk` (`brand`), `Frame`, `PublicFrame`, `PublicFoot` (`public-frame`)                                   | The mark, and what is around the pages someone sees who is not signed in                                           |

## How it looks

One screen. The side with the hawk is always there, the page beside it is as white, a thin line is all that parts them, and what is open stands to the right of its list. A new page keeps to that: its first line at the same height as the others, thin rules in place of boxes, and nothing on it that nobody asked for. Small screens come first: every page works from 320 pixels, by touch and by keyboard.

Colors are names in `src/app/globals.css`, light and dark, and there are no others. The site is light whatever a computer is set to. Dark mode is a switch for someone signed in, beside the name at the side or under More on a phone, and a cookie keeps it in that browser (`src/site/look.ts`). `dark:` in a class follows the switch. They are the colors of a hawk: white, black and brown. Brown, with the eye, is what waits for the person and nothing else, and the amber is only ever in the eye. Red is what failed. Titles, counts and prices are in Hedvig Letters Serif, everything else in Hedvig Letters Sans. Both have one weight, so what matters more is larger or darker, never bold.

The hawk at the side shows what is going on: it looks at what someone types, looks up when jobs are found, and flies off with an application that was sent. Tell it with `tellHawk("sent")` in the browser, or put `<HawkHears news="done" />` on a page. It never says anything that is not in words on the page too, a screen reader does not meet it, and it keeps still for people who asked their computer for less motion.

## How it talks

In plain, short sentences: what happened, and what to do now. No dashes that join sentences, no exclamation marks, and no promise that nobody can keep. `src/site/copy.test.ts` checks this.

Nothing is submitted for a person before their yes, and the page says what the yes is for. Keep it that way in every new page.

## The content policy

`src/proxy.ts` gives each page a policy with a nonce of its own (`src/site/headers.ts`). A page takes scripts, styles, fonts and pictures only from this site.

- No `style` attribute in what the server draws: the browser drops it. Use classes, and `<img>` in place of `next/image`, which writes one. The only one let in is `display:none`, with which React hides a drawing that comes late.
- Nothing goes in a frame, and this site goes in no one's.
- A form is sent only to this site, except on pages under `/oauth/`.
- A file such as `/profile/resume.pdf` keeps its ending in the address. That leaves it out of the policy for pages, which would keep the browser from showing it.
- The preview of a resume is the real PDF, made by the server and drawn on a canvas with PDF.js. The browser's own viewer would need a frame, and a phone shows only the first page in one.
