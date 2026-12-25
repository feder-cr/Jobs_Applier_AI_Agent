import { open, seal } from "../crypto";

/** A person's resume as it is kept in the database. The purpose names the table it belongs to. */
export const sealJson = (purpose: string, personId: string, value: unknown): Buffer =>
  seal(purpose, personId, JSON.stringify(value));

export const openJson = <T>(purpose: string, personId: string, sealed: Uint8Array): T =>
  JSON.parse(open(purpose, personId, sealed).toString()) as T;
