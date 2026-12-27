// Reads the document an app publishes about itself. Whoever starts a sign-in chooses the address, so this is the one
// place where the server goes where a stranger sends it, and it goes only to the public internet.
import { type LookupAddress, lookup } from "node:dns";
import { type RequestOptions, request } from "node:https";
import { BlockList, type LookupFunction } from "node:net";

const MOST_BYTES = 20 * 1024;
const SECONDS = 5;

const NOT_PUBLIC = new BlockList();
for (const [network, bits] of [
  ["0.0.0.0", 8],
  ["10.0.0.0", 8],
  ["100.64.0.0", 10],
  ["127.0.0.0", 8],
  ["169.254.0.0", 16],
  ["172.16.0.0", 12],
  ["192.0.0.0", 24],
  ["192.0.2.0", 24],
  ["192.88.99.0", 24],
  ["192.168.0.0", 16],
  ["198.18.0.0", 15],
  ["198.51.100.0", 24],
  ["203.0.113.0", 24],
  ["224.0.0.0", 3],
] as const)
  NOT_PUBLIC.addSubnet(network, bits, "ipv4");
// Two ways to write an IPv4 address as an IPv6 one, and the addresses for documentation.
NOT_PUBLIC.addSubnet("2001::", 32, "ipv6");
NOT_PUBLIC.addSubnet("2002::", 16, "ipv6");
NOT_PUBLIC.addSubnet("2001:db8::", 32, "ipv6");
const PUBLIC_V6 = new BlockList();
PUBLIC_V6.addSubnet("2000::", 3, "ipv6");

export function isPublic({ address, family }: LookupAddress): boolean {
  if (family === 4) return !NOT_PUBLIC.check(address, "ipv4");
  return PUBLIC_V6.check(address, "ipv6") && !NOT_PUBLIC.check(address, "ipv6");
}

/** Decides as the connection is made, so a name that answers with another address the second time gains nothing. */
const publicOnly: LookupFunction = (host, options, done) => {
  lookup(host, { ...options, all: true }, (error, addresses) => {
    if (error) return done(error, "", 0);
    if (!addresses.every(isPublic)) return done(new Error("This name leads to a private address."), "", 0);
    if (options.all) return done(null, addresses);
    const [first] = addresses as [LookupAddress];
    done(null, first.address, first.family);
  });
};

/** An address a document can be read from: https, a name with a dot, written the one way there is to write it. */
export function isDocumentUrl(address: string): boolean {
  const url = URL.canParse(address) ? new URL(address) : null;
  return (
    url !== null &&
    url.href === address &&
    address.length <= 500 &&
    url.protocol === "https:" &&
    url.pathname !== "/" &&
    !url.username &&
    !url.password &&
    !address.includes("#") &&
    /\.[a-z][a-z0-9-]*$/.test(url.hostname) // an IP address ends in a digit or a bracket
  );
}

type Send = (url: string, options: RequestOptions) => ReturnType<typeof request>;

/** The JSON at this address, or an error. A redirect is an error too: it would lead somewhere nobody checked. */
export function readDocument(address: string, send: Send = request): Promise<unknown> {
  return new Promise((resolve, reject) => {
    const signal = AbortSignal.timeout(SECONDS * 1000);
    const asked = send(address, { lookup: publicOnly, signal, headers: { accept: "application/json" }, agent: false });
    asked.on("error", reject);
    asked.on("response", (response) => {
      const type = response.headers["content-type"] ?? "";
      const refuse = (why: string) => {
        reject(new Error(why));
        asked.destroy();
      };
      if (response.statusCode !== 200) return refuse(`The document answered ${response.statusCode}.`);
      if (!/^application\/([\w.-]+\+)?json\b/i.test(type)) return refuse("The document is not JSON.");
      const chunks: Buffer[] = [];
      let size = 0;
      response.on("error", reject);
      response.on("data", (chunk: Buffer) => {
        size += chunk.length;
        if (size > MOST_BYTES) return refuse("The document is too large.");
        chunks.push(chunk);
      });
      response.on("end", () => {
        try {
          resolve(JSON.parse(Buffer.concat(chunks).toString()));
        } catch {
          reject(new Error("The document is not JSON."));
        }
      });
    });
    asked.end();
  });
}
