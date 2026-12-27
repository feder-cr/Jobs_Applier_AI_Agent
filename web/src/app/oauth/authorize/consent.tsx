import type { Asked } from "@/server/oauth/authorize";
import { isThisComputer } from "@/server/oauth/clients";
import { Alone, Decision, Refused, Rules } from "@/ui/alone";
import { Button, ButtonLink } from "@/ui/button";

const CANNOT = "This app cannot be connected";

/** What is wrong with the request, where there is no address that could be told. */
export function Unknown({ message }: { message: string }) {
  return (
    <Alone title={CANNOT}>
      <Refused message={message} />
      <ButtonLink href="/connect" className="mt-6">
        How to connect an app
      </ButtonLink>
    </Alone>
  );
}

/** Nobody is sent on without a press: anyone can name an app, and with it the site this leads to. */
export function AskedWrongly({ answer }: { answer: string }) {
  return (
    <Alone title={CANNOT}>
      <Refused message="The app asked in a way that AIHawk does not know. Nothing was let in. Its makers can mend it." />
      <a href={answer} rel="noreferrer" className="link mt-6 inline-block">
        Go back to {new URL(answer).host}
      </a>
    </Alone>
  );
}

export function Consent({ asked, email, request }: { asked: Asked; email: string; request: string }) {
  const { client, redirectUri } = asked;
  const goesTo = new URL(redirectUri);
  const here = isThisComputer(goesTo);
  return (
    <Alone
      wide
      title={`Let ${client.name} use AIHawk for you?`}
      name={client.name}
      intro={
        <>
          <p>
            {client.site ? `${client.site} says this app is ${client.name}.` : `The app calls itself ${client.name}.`}
          </p>
          <p>You are signed in as {email}.</p>
        </>
      }
    >
      <form method="post" action="/oauth/decision">
        <Rules
          may={[
            "It can",
            [
              "read your details, your resume and your applications",
              "read the mail in your AIHawk inbox",
              "find jobs, score them and change what you look for",
              "have applications filled in, and propose answers and resumes",
            ],
          ]}
          never={[
            "It can never",
            ["send an application", "approve a form, an answer or a resume for you", "buy anything"],
          ]}
        />
        <p className="mt-6 max-w-[60ch]">
          What it reads goes to the company behind the app. You can sign it out under Account at any time.
        </p>
        <input type="hidden" name="request" value={request} />
        <Decision
          careful={here || !client.site}
          actions={
            <>
              <Button look="main" size="lg" type="submit" name="answer" value="allow">
                Allow
              </Button>
              <Button size="lg" type="submit" name="answer" value="deny">
                Don’t allow
              </Button>
            </>
          }
        >
          {here
            ? "The answer goes to a program on this computer. AIHawk cannot check which one, so say yes only if you started this yourself a moment ago."
            : client.site
              ? `The answer goes to ${goesTo.host}.`
              : `The answer goes to ${goesTo.host}. AIHawk cannot check who runs it, so say yes only if you started this there a moment ago.`}
        </Decision>
      </form>
    </Alone>
  );
}
