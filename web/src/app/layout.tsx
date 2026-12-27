import type { Metadata, Viewport } from "next";
import { connection } from "next/server";
import type { ReactNode } from "react";
import { SITE_URL } from "@/site/config";
import { isDark } from "@/site/look";
import { mono, sans, serif } from "@/ui/fonts";
import "./globals.css";

export const metadata: Metadata = {
  metadataBase: new URL(SITE_URL),
  title: { default: "AIHawk: it fills in the application, you press send", template: "%s · AIHawk" },
  description:
    "Find jobs that fit your resume, free. AIHawk fills in each company's own form, shows it to you, and sends it when you say so. Open source.",
  openGraph: { type: "website", siteName: "AIHawk", url: "/" },
  twitter: { card: "summary_large_image" },
};

export async function generateViewport(): Promise<Viewport> {
  return {
    width: "device-width",
    initialScale: 1,
    viewportFit: "cover",
    themeColor: (await isDark()) ? "#14110e" : "#ffffff",
  };
}

export default async function RootLayout({ children }: { children: ReactNode }) {
  // Every page is drawn when it is asked for. One drawn at build time would lack the nonce the content policy asks of
  // its scripts, and the browser would run none of them.
  await connection();
  return (
    <html
      lang="en"
      data-look={(await isDark()) ? "dark" : undefined}
      className={`${sans.variable} ${serif.variable} ${mono.variable}`}
    >
      <body>{children}</body>
    </html>
  );
}
