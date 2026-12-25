// The whole of AIHawk in memory, with invented people, to build and photograph the pages. Restarting forgets everything.
// The codes and companies that lead to each state are listed in web/README.md.
import type { PersonApi, PublicApi } from "@/contract/api";
import { ApiError } from "@/contract/errors";
import { FREE_APPLICATIONS, PACKS, PRICE_CENTS, TERMS_VERSION } from "@/server/offer";
import { SITE_URL } from "../config";
import { FakePerson } from "./person";

interface World {
  people: Map<string, FakePerson>;
  signIns: Map<string, { email: string; tries: number }>;
}
// Kept on the global object so that saving a file does not empty it.
const kept = globalThis as { aihawkFake?: World };
kept.aihawkFake ??= { people: new Map(), signIns: new Map() };
const world = kept.aihawkFake;

function personFor(email: string): FakePerson {
  const found = world.people.get(email);
  if (found) return found;
  const made = new FakePerson(email);
  world.people.set(email, made);
  return made;
}

// The key carries the address, so a browser stays signed in when the server starts again.
const keyFor = (email: string) => `ahk_fake_${Buffer.from(email).toString("base64url")}`;

const api: PublicApi = {
  offer: async () => ({
    freeApplications: FREE_APPLICATIONS,
    priceCents: PRICE_CENTS,
    currency: "usd",
    packs: PACKS,
    packsOnSale: true,
    termsVersion: TERMS_VERSION,
    termsUrl: `${SITE_URL}/terms`,
    privacyUrl: `${SITE_URL}/privacy`,
  }),
  async startSignIn(email) {
    if (!/^\S+@\S+\.\S+$/.test(email))
      throw new ApiError(400, "invalid_email", "That does not look like an email address.");
    if (email.startsWith("many@"))
      throw new ApiError(429, "too_many_codes", "We sent several codes to this address already. Try again in an hour.");
    const signInId = crypto.randomUUID();
    world.signIns.set(signInId, { email, tries: 5 });
    return { signInId, sentTo: email.replace(/^(.)[^@]*/, "$1***"), expiresInSeconds: 600 };
  },
  async verifySignIn({ signInId, code }) {
    const started = world.signIns.get(signInId);
    if (!started || started.tries === 0 || code === "00000000")
      throw new ApiError(410, "code_expired", "This code has expired. Ask for a new one.");
    if (code !== "12345678") {
      started.tries -= 1;
      throw new ApiError(400, "wrong_code", "That is not the code we sent.", { triesLeft: started.tries });
    }
    world.signIns.delete(signInId);
    const created = !world.people.has(started.email);
    const me = personFor(started.email);
    return { apiKey: keyFor(started.email), keyId: me.keyId, email: started.email, created };
  },
  async signedIn(apiKey): Promise<PersonApi | null> {
    const email = apiKey.startsWith("ahk_fake_") ? Buffer.from(apiKey.slice(9), "base64url").toString() : "";
    if (!email) return null;
    const me = personFor(email);
    return me.signedOut ? null : me;
  },
};

export function fakeBackend(): PublicApi {
  return api;
}
