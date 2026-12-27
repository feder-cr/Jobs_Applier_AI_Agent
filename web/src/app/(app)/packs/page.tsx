import type { Metadata } from "next";
import { requirePerson } from "@/site/session";
import { dollars, plural } from "@/site/words";
import { Page, Part, Top } from "@/ui/heading";
import { Table } from "@/ui/table";
import { At } from "@/ui/when";
import { Buy } from "./buy";

export const metadata: Metadata = { title: "Packs" };

const PAID = { pending: "Not paid", paid: "Paid", refunded: "Refunded" };

export default async function PacksPage() {
  const me = await requirePerson();
  const [account, purchases] = await Promise.all([me.account(), me.purchases()]);
  const { free, paid, total } = account.applicationsLeft;
  // Closing the checkout leaves one of these behind each time. Only a fresh one can still turn into a payment.
  const hourAgo = Date.now() - 3_600_000;
  const shown = purchases.filter((one) => one.status !== "pending" || Date.parse(one.createdAt) > hourAgo);
  return (
    <Page>
      <Top title={`${plural(total, "application")} left`}>
        <p className="text-balance">
          {free > 0 && paid > 0 && `${free} free and ${paid.toLocaleString("en-US")} bought.`}
          {total === 0 && account.packsOnSale && "A pack lets you go on applying."}
        </p>
      </Top>
      <Part id="buy" title="Buy a pack" hint={`${dollars(account.priceCents)} for each application`}>
        {account.packsOnSale ? <Buy packs={account.packs} /> : <p>Packs are not on sale yet.</p>}
        <p className="mt-5 max-w-[68ch] text-muted">
          An application that fails is not charged, and neither is one you decide not to send.
          {account.packsOnSale &&
            " You pay on the checkout page that opens, which also shows any tax. AIHawk never sees your card."}
        </p>
      </Part>
      {shown.length > 0 && (
        <Part id="bought" title="What you bought">
          <Table label="Purchases" head={["Pack", "When", "Price"]}>
            {shown.map((one) => (
              <tr key={one.purchaseId}>
                <td>
                  <span>{plural(one.applications, "application")}</span>
                  <span className="block text-muted text-sm">
                    {PAID[one.status]}
                    {one.takenBack > 0 && one.takenBack < one.applications && `, ${one.takenBack} taken back`}
                  </span>
                </td>
                <td className="text-muted">
                  <At at={one.paidAt ?? one.createdAt} />
                </td>
                <td>{dollars(one.amountCents)}</td>
              </tr>
            ))}
          </Table>
        </Part>
      )}
    </Page>
  );
}
