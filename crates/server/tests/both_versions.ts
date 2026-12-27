// The version of the site in web/, for both_versions.rs: it reads what this one wrote, and writes something to be read.
const given = JSON.parse(process.env.GIVEN);
const from = (path) => import(`${process.env.WEB}/${path}`);
const { migrate } = await from("db/migrate.ts");
const { publicApi } = await from("src/server/api.ts");
const { closeDb } = await from("src/server/db.ts");
const { addressFor } = await from("src/server/inbox.ts");
const { findKey } = await from("src/server/keys.ts");
const { settle } = await from("src/server/purchases.ts");

const read = async (apiKey) => {
  const me = await publicApi.signedIn(apiKey);
  const [account, profile, keys, purchases, inbox] = await Promise.all([
    me.account(),
    me.profile(),
    me.keys(),
    me.purchases(),
    me.inbox({}),
  ]);
  return { account, profile, keys, purchases, inbox };
};

const applied = await migrate(process.env.DATABASE_URL);
await settle(given.payment);
const jane = await read(given.apiKey);

// Mary begins there and is let in here, and John the other way round.
const visitor = { ip: "203.0.113.7" };
const { apiKey } = await publicApi.verifySignIn({ ...given.mary, acceptTerms: true, device: "A test" }, visitor);
const api = await publicApi.signedIn(apiKey);
const profile = await api.updateProfile(given.patch);
await addressFor(await findKey(apiKey, "person"), profile);
const { purchaseId } = await api.startPurchase({ applications: 250 });
const mary = await read(apiKey);
const { signInId } = await publicApi.startSignIn("john.roe@example.com", visitor);
await closeDb();
console.log(JSON.stringify({ applied, jane, mary, apiKey, purchaseId, signInId }));
