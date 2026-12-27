import {
  createCipheriv,
  createDecipheriv,
  createHash,
  createHmac,
  hkdfSync,
  randomBytes,
  timingSafeEqual,
} from "node:crypto";
import { env } from "./env";

const VERSION = 1; // first byte of everything sealed, so that the way of sealing can change one day
const NONCE = 12;
const TAG = 16;

/** Each purpose has a key of its own, so what was sealed as one thing never opens as another. */
function keyFor(purpose: string): Buffer {
  return Buffer.from(hkdfSync("sha256", env().AIHAWK_SECRET, "", `aihawk/${VERSION}/${purpose}`, 32));
}

/**
 * Encrypts something for the person it belongs to. It opens only with the same purpose and the same owner, so a value
 * copied into another person's row is worthless.
 */
export function seal(purpose: string, owner: string, plain: string | Uint8Array): Buffer {
  const nonce = randomBytes(NONCE);
  const cipher = createCipheriv("aes-256-gcm", keyFor(purpose), nonce, { authTagLength: TAG });
  cipher.setAAD(Buffer.from(owner));
  const sealed = Buffer.concat([cipher.update(plain), cipher.final()]);
  return Buffer.concat([Buffer.of(VERSION), nonce, cipher.getAuthTag(), sealed]);
}

/** Throws when the value was changed, sealed for something or someone else, or sealed with another AIHAWK_SECRET. */
export function open(purpose: string, owner: string, sealed: Uint8Array): Buffer {
  const bytes = Buffer.from(sealed);
  const start = 1 + NONCE + TAG;
  if (bytes[0] !== VERSION || bytes.length < start) throw new Error("This is not a sealed value.");
  const decipher = createDecipheriv("aes-256-gcm", keyFor(purpose), bytes.subarray(1, 1 + NONCE), {
    authTagLength: TAG,
  });
  decipher.setAAD(Buffer.from(owner));
  decipher.setAuthTag(bytes.subarray(1 + NONCE, start));
  return Buffer.concat([decipher.update(bytes.subarray(start)), decipher.final()]);
}

/** 256 random bits in letters that fit a header and a URL. */
export function randomSecret(): string {
  return randomBytes(32).toString("base64url");
}

/** For secrets made by `randomSecret`: nobody can guess 256 random bits, so a slow password hash would add nothing. */
export function hashSecret(secret: string): Buffer {
  return createHash("sha256").update(secret).digest();
}

/** For what can be guessed, like eight digits: without AIHAWK_SECRET a copy of the database does not tell it. */
export function keyedHash(purpose: string, value: string): Buffer {
  return createHmac("sha256", keyFor(purpose)).update(value).digest();
}

/** Compares two secrets in a time that says nothing about where they differ, nor how long they are. */
export function sameSecret(one: string, other: string): boolean {
  return timingSafeEqual(hashSecret(one), hashSecret(other));
}
