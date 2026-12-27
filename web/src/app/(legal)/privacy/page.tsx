import type { Metadata } from "next";
import Link from "next/link";
import { Lines, Paper, Says, Write } from "../paper";

export const metadata: Metadata = {
  title: "Privacy",
  description: "What AIHawk keeps about you and why, who gets what, and how to delete it.",
  alternates: { canonical: "/privacy" },
};

export default function PrivacyPage() {
  return (
    <Paper title="Privacy" date="2026-12-27">
      <Says title="Who runs this">
        <p>
          AIHawk’s website is run by Tsenta, Inc., which also runs the service that finds the jobs and sends the
          applications. For questions about your data, write to <Write />.
        </p>
      </Says>
      <Says title="What is kept, and why">
        <Lines
          lines={[
            ["Your email,", "to sign you in and to tell you when a company wrote."],
            ["Your resume, your details and what you look for,", "to find jobs and fill in the forms."],
            [
              "Your applications,",
              "with the answers and how each one went, so that you can read them and none goes out twice.",
            ],
            [
              "What companies write to your AIHawk address,",
              "so that you can read it here, and because some send a code before they take an application.",
            ],
            [
              "What your own AI made for you, and the computers you linked for it,",
              "if you connect one. AIHawk never gets your sign-in to ChatGPT or Claude.",
            ],
            ["What you bought and how many applications you used,", "to know what you have left."],
            [
              "What is signed in as you,",
              "so that you can sign it out. The network address you sign in from is kept for a day at most, to stop people who guess codes.",
            ],
          ]}
        />
        <p>
          One cookie keeps you signed in. Another remembers dark mode, if you switch it on. There are no others.
        </p>
      </Says>
      <Says title="Who gets what">
        <Lines
          lines={[
            [
              "The company you apply to",
              "gets its form and your resume. What it does with them is up to its own rules.",
            ],
            [
              "The companies that work for us,",
              "such as those that host the site, send its email and take the payments, get what their part needs. AIHawk never sees your card.",
            ],
            [
              "Context.dev,",
              "which draws the logos of companies, gets the web address of each company in a list and the network address you ask from, but not who you are.",
            ],
            [
              "Your own AI,",
              "if you link a computer, gets your resume, the job or the questions you ask it about, and your details when it answers questions. They go from that computer to OpenAI or Anthropic, under your own account.",
            ],
            [
              "An app you connect,",
              "such as Claude or ChatGPT, can read your details, resume, applications and mail until you disconnect it.",
            ],
            [
              "PostHog,",
              "if you use the terminal app, gets how the app is used, without your name, your answers or your jobs.",
            ],
          ]}
        />
      </Says>
      <Says title="How long">
        <p>Until you delete it. A code to sign in works for ten minutes.</p>
      </Says>
      <Says title="How to delete it">
        <p>
          Press Delete my data, under{" "}
          <Link href="/account" className="link">
            Account
          </Link>
          . What is on this website is deleted at once. The rest is deleted as soon as nothing of yours is being sent
          any more.
        </p>
        <p>
          Your account stays: your email, how many applications you used and what you bought, so that the free ones are
          given once. So do totals for billing, and a coded mark of each application, so that none goes out twice.
          Companies keep what they already received. To have the account itself deleted, write to <Write />.
        </p>
      </Says>
      <Says title="Your rights">
        <p>
          You can ask what is kept about you, get a copy, have it put right or deleted, and say no to a use of it. Write
          to <Write />. If our answer does not help, you can go to the data protection office of your country.
        </p>
      </Says>
    </Paper>
  );
}
