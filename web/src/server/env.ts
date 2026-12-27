// The server's settings, listed in .env.example. Read when first needed and not when a module loads, so that a build
// needs none of them, and checked together, so that a wrong deployment fails at its first request and says why.
import { z } from "zod";
import { SITE_URL } from "../site/config";

const settings = z.object({
  DATABASE_URL: z.string().min(1),
  AIHAWK_SECRET: z.string().refine((secret) => Buffer.byteLength(secret) >= 32, "needs 32 bytes or more"),
  TSENTA_API_KEY: z.string().min(1),
  TSENTA_API_URL: z.url().default("https://api.tsenta.com/api/v1/partner"),
  SITE_URL: z.url().default(SITE_URL),
  CRON_SECRET: z.string().min(16).optional(),
  CHATGPT_PLAN_LINK: z.enum(["on", "off"]).default("off"),
  LOGOS_API_URL: z.url().default("https://logos.context.dev"),
  LOGOS_CLIENT_ID: z.string().min(1).optional(),
  EMAIL_API_URL: z.url().default("https://api.resend.com"),
  EMAIL_API_KEY: z.string().min(1).optional(),
  EMAIL_FROM: z.string().min(3).optional(),
  PAYMENTS_API_URL: z.url().default("https://live.dodopayments.com"),
  PAYMENTS_API_KEY: z.string().min(1).optional(),
  PAYMENTS_PRODUCT_ID: z.string().min(1).optional(),
  PAYMENTS_WEBHOOK_SECRET: z.string().min(1).optional(),
});

type Env = z.infer<typeof settings>;

export function env(): Env {
  const read = settings.safeParse(process.env);
  if (read.success) return read.data;
  // Names and rules only: a value here can be a secret.
  const wrong = read.error.issues.map((issue) => `${issue.path.join(".")} ${issue.message}`);
  throw new Error(`The server's settings are wrong. ${wrong.join(". ")}.`);
}
