import type { Account } from "../contract/schema";
import { readLeft } from "./balance";
import { db } from "./db";
import type { Person } from "./keys";
import { PACKS, PRICE_CENTS, packsOnSale } from "./offer";
import { readProfile } from "./profile";

export async function readAccount(person: Person): Promise<Account> {
  const [applicationsLeft, { ready }, bought] = await Promise.all([
    readLeft(person.id),
    readProfile(person),
    db().query("SELECT 1 FROM purchases WHERE person_id = $1 AND status <> 'pending' LIMIT 1", [person.id]),
  ]);
  return {
    email: person.email,
    applicationsLeft,
    hasBought: bought.rowCount === 1,
    priceCents: PRICE_CENTS,
    packs: PACKS,
    packsOnSale: packsOnSale(),
    ready,
  };
}
