import type { NextConfig } from "next";
import { SECURITY_HEADERS } from "./src/site/headers";

const nextConfig: NextConfig = {
  poweredByHeader: false,
  // The resume templates read their fonts from disk when they draw, which no import shows.
  outputFileTracingIncludes: { "/**": ["./src/resume/fonts/*.ttf"] },
  devIndicators: false,
  // Next.js writes an AGENTS.md of its own into this folder otherwise.
  agentRules: false,
  experimental: {
    // A resume may be 4 MB, and the form around it takes a little more.
    serverActions: { bodySizeLimit: "4.4mb" },
    // Going back to a place seen a moment ago is instant. What a person changes asks for the pages again. A page that was
    // read ahead (`static`) is kept for 5 minutes otherwise, and an application moves on in that time.
    staleTimes: { dynamic: 30, static: 30 },
  },
  headers: async () => [{ source: "/:path*", headers: SECURITY_HEADERS }],
};

export default nextConfig;
