import type { Metadata } from "next";
import { attempt } from "@/site/answer";
import { signInPath } from "@/site/next-param";
import { myAccount, person } from "@/site/session";
import { plural } from "@/site/words";
import { ButtonLink } from "@/ui/button";
import { HawkHears } from "@/ui/mascot";
import { Message } from "@/ui/message";
import { WaitForPayment } from "./wait-for-payment";

export const metadata: Metadata = { title: "Your pack" };

/** Where the checkout leads back to, for the website and for the terminal app alike. It adds how it went as `status`. */
export default async function PackDonePage({ searchParams }: PageProps<"/packs/done">) {
  const { purchase: id, status } = await searchParams;
  const me = await person();
  if (!me) {
    // Paid from the terminal, in a browser that never signed in here. We cannot say more without knowing who it is.
    const back = signInPath(typeof id === "string" ? `/packs/done?${new URLSearchParams({ purchase: id })}` : "/packs");
    return (
      <Message title="Back from the checkout" action={<ButtonLink href={back}>Sign in to see it here</ButtonLink>}>
        If you started in the terminal, go back there. It notices the payment by itself, within a minute, and shows what
        you have left. You can close this page.
      </Message>
    );
  }
  const read = typeof id === "string" ? await attempt(() => me.purchase(id)) : null;
  if (!read?.ok) {
    return (
      <Message title="We do not know this purchase" action={<ButtonLink href="/packs">Your packs</ButtonLink>}>
        <span className="[overflow-wrap:anywhere]">
          It may belong to another account than {me.email}. Sign in with the email you bought it with.
        </span>
      </Message>
    );
  }
  const purchase = read.value;
  if (purchase.status === "refunded") {
    const { applications, takenBack } = purchase;
    const all = takenBack === applications;
    return (
      <Message
        title={all ? "This pack was refunded" : "This pack had a refund"}
        action={<ButtonLink href="/packs">Your packs</ButtonLink>}
      >
        The money goes back the way it came.{" "}
        {takenBack === 0
          ? "Its applications were used already, so none are taken off your account."
          : `${all ? "Its" : `${takenBack} of its ${applications}`} applications are taken off your account.`}
      </Message>
    );
  }
  if (purchase.status === "pending" && (status === "failed" || status === "cancelled")) {
    return (
      <Message
        title="The payment did not go through"
        action={
          <ButtonLink look="main" href="/packs">
            Try again
          </ButtonLink>
        }
      >
        Nothing was added and nothing was charged. Another card may work, or your bank can tell you why.
      </Message>
    );
  }
  const left = (await myAccount())?.applicationsLeft.total;
  return (
    <div aria-live="polite">
      {purchase.status === "pending" ? (
        <WaitForPayment since={purchase.createdAt} />
      ) : (
        <Message
          title={`${plural(purchase.applications, "application")} added`}
          action={
            <>
              <ButtonLink look="main" size="lg" href="/jobs">
                Find jobs
              </ButtonLink>
              <ButtonLink look="quiet" href="/packs">
                Your packs
              </ButtonLink>
            </>
          }
        >
          {left !== undefined && `You have ${left.toLocaleString("en-US")} left. `}
          If you bought it from the terminal, it is there too.
          <HawkHears news="done" />
        </Message>
      )}
    </div>
  );
}
