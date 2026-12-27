# Security

## Report a problem privately

Do not open a public issue or a pull request for a security problem. Report it privately with GitHub's private vulnerability reporting:

1. Open the repository's **Security** tab.
2. Choose **Report a vulnerability**. Direct link: https://github.com/feder-cr/Jobs_Applier_AI_Agent/security/advisories/new

That is the place for everything in this repository: the terminal program, the website and its API, and the MCP server. If what you found is in the service AIHawk applies through, report it here too, and it is passed on.

Say what you found, how to reproduce it, and what you think a person could lose. Do not include a real person's CV, e-mail or sign-in, or a working API key. Replace them with invented ones. Try it on your own account or your own copy, never on someone else's.

No response time is promised. The report stays private until it is fixed or until you and the maintainer agree on what to publish.

## What matters most here

AIHawk holds a person's resume and details, reads what strangers write, and sends applications in a person's name. The problems that matter most are these:

1. **Sending without the person's yes.** An application goes only after the person approved the form they read, or said yes to a list of jobs without review. An agent's sign-in opens no way to send, approve, answer an employer or buy. Any way around that is a serious problem.
2. **One person reaching another's data**, a way to guess the code of a sign-in, or a sign-in that opens more than it should: an agent's opens the tools at `/mcp`, a linked computer's opens its own three kinds of work.
3. **A stranger's text steering an AI or a screen.** Postings, forms and messages reach the person's AI as data, apart from the instructions, and the AI inside AIHawk has no tools. What it proposes is checked, and waits for the person. The terminal drops the characters that could repaint it, and the website never puts a company's words in as HTML.
4. **Keys and sign-ins.** See below.
5. **Applications nobody paid for**, such as a payment that was made up, or a balance that can be spent twice.

## Where things are kept

**On the website's server.** The service AIHawk applies through is opened by one key of AIHawk's own, for everyone. It is a setting of the server: it is not in the database, and no person, terminal or agent gets it. A person's details, resumes, forms, answers, scores and the list of their messages are encrypted (AES-256-GCM), each for its owner, with a secret that is not in the database. Sign-in keys and tokens are kept as hashes, and so are the eight digits that sign someone in, which work once, for ten minutes and five tries. In plain are email addresses, the AIHawk address too, the names of devices and files, what the person searches for, which jobs they scored, applied to or made a resume for, with the companies and titles, how the applications stand, how many were used and what was bought, for ten minutes, roughly where a computer being linked is, and, for up to a day, the network address someone signs in from, to limit tries.

**At the service AIHawk applies through.** The resume, the details and the applications, because it fills in the forms, and what companies write to the person's AIHawk address. The text of a message stays there and is read when it is opened. The [privacy policy](https://aihawk.app/privacy) names the service.

**At the companies that send AIHawk's email and take the payments.** The first gets the person's email address with what AIHawk writes to it: the code of a sign-in, or that a company wrote, with its name and the subject. The second gets the email address, the pack and the card. AIHawk never sees the card, and keeps what was paid and refunded.

**On the person's computer.** `~/.aihawk` holds the key of this computer to AIHawk (`account`), and, for those who use them, the sign-in to ChatGPT (`chatgpt.json`), which plan does the AI work (`plan`) and the key of `aihawk link` (`link`). A `key` file of an earlier version is left there, unread. Claude Code keeps its own sign-in, which AIHawk does not read. On macOS and Linux only the person can read these files. [What else is there](docs/configuration.md).

A person can sign each device and agent out, and erase their data, on the website under Account. Erasing keeps the account, how many applications were used and what was bought, so that the free ones are given once. It takes nothing back from a company that already has an application. What the service has is deleted as soon as nothing of the person's is being sent any more.

Do not paste a key or a file from the AIHawk folder into an issue or a pull request.

## Known and accepted

- **Some companies' sites save a draft while a form is filled in for review.** Nothing is submitted until the person approves, but the company can have the draft.
- **Without review, the forms go unread.** The person can choose that for a list of jobs, and then answers for what is in them.
- **An agent reads what the person lets it read:** the resume, the details, jobs, forms and messages. That goes to the company behind the agent. A posting or a message can try to steer an agent in ways AIHawk cannot see, which is why it cannot send.
- **An agent that runs commands on the person's computer can run `aihawk` too**, and give the yes that a command asks for. The commands cannot tell who typed it.
- **The person's own AI is another company's service.** What it is asked about leaves for that company, under the person's own account there.
- **The scripts that start the terminal program trust GitHub.** They compare what arrives with the hashes in the same release. `gh attestation verify` says from which commit and by which workflow a program was built.
