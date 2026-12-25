import type { ReactNode } from "react";
import type { Offer } from "@/contract/schema";
import { dollars } from "@/site/words";
import { cx } from "../cx";
import { LandingPart, THREE } from "./part";

const list = new Intl.ListFormat("en-GB", { type: "disjunction" });
const packWords = (pack: Offer["packs"][number]) =>
  `${dollars(pack.amountCents)} for ${pack.applications.toLocaleString("en-US")}`;

export function Price({ offer }: { offer: Offer }) {
  return (
    <LandingPart
      id="price"
      title="You pay for applications that go out."
      text="There is no subscription, and nothing renews by itself."
    >
      <dl className={cx("grid gap-y-7", THREE)}>
        <Tag price="$0" name="to look">
          Search jobs, read them and keep your search. Your own AI costs nothing here either, whatever it charges you.
        </Tag>
        <Tag price="$0" name={`for ${offer.freeApplications} applications`}>
          Once for each person, without a card. They have no end date.
        </Tag>
        <Tag price={dollars(offer.priceCents)} name="for each one after that">
          In packs: <b className="nums text-ink">{list.format(offer.packs.map(packWords))}</b>. An application that
          fails is not charged, and neither is one you decide not to send.
          {!offer.packsOnSale && " Packs are not on sale yet."}
        </Tag>
      </dl>
    </LandingPart>
  );
}

function Tag({ price, name, children }: { price: string; name: string; children: ReactNode }) {
  return (
    <div className="@max-xl:grid @max-xl:grid-cols-[6.5rem_minmax(0,1fr)] @max-xl:gap-x-4">
      <dt className="@max-xl:contents">
        <span className="display nums block text-[2.5rem] @xl:text-[clamp(2.75rem,3.6vw,3.25rem)] @max-xl:row-span-2">
          {price}
        </span>
        <span className="block leading-snug @xl:mt-3">{name}</span>
      </dt>
      <dd className="mt-1.5 max-w-[42ch] text-pretty text-muted text-sm">{children}</dd>
    </div>
  );
}
