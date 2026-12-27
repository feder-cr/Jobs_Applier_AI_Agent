import type { Metadata } from "next";
import { redirect } from "next/navigation";
import { safeNext, whySignIn } from "@/site/next-param";
import { person } from "@/site/session";
import { SignIn } from "./sign-in";

export const metadata: Metadata = { title: "Sign in", robots: { index: false } };

export default async function SignInPage({ searchParams }: PageProps<"/sign-in">) {
  const next = safeNext((await searchParams).next);
  if (await person()) redirect(next);
  return <SignIn next={next} why={whySignIn(next)} />;
}
