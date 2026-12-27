/** Sent with every answer. The content policy is apart, because it changes with every page: see `contentPolicy`. */
export const SECURITY_HEADERS = [
  { key: "Strict-Transport-Security", value: "max-age=63072000; includeSubDomains" },
  { key: "X-Content-Type-Options", value: "nosniff" },
  { key: "X-Frame-Options", value: "DENY" },
  { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
  { key: "Cross-Origin-Opener-Policy", value: "same-origin-allow-popups" },
  {
    key: "Permissions-Policy",
    value: "camera=(), microphone=(), geolocation=(), payment=(), usb=(), browsing-topics=()",
  },
];

/** The hash of `display:none`, the one style attribute let in: React hides a piece of a drawing that way when it comes
 * after the rest of the page. */
const DISPLAY_NONE = "'sha256-aqNNdDLnnrDOnTNdkJpYlAxKVJtLt9CtFLklmInuUAE='";

/** Draws the logo of a company by its web address, and asks to be embedded: https://docs.context.dev/brand/logo-link */
export const LOGOS = "https://logos.context.dev";

/** Nothing from anyone else's server but the logos of companies: no script, no font, no frame. */
export function contentPolicy(nonce: string, { path, dev }: { path: string; dev: boolean }): string {
  // The consent page answers with a redirect to the app that asked, which `form-action` would stop. The address it
  // goes to is checked there, against the ones that app registered.
  const forms = path.startsWith("/oauth/") ? "" : "form-action 'self'; ";
  // React's error overlay needs eval, and hot reload writes style tags. Neither exists in a build.
  const scripts = dev ? " 'unsafe-eval'" : "";
  const styles = dev ? "'unsafe-inline'" : `'nonce-${nonce}'; style-src-attr 'unsafe-hashes' ${DISPLAY_NONE}`;
  return (
    `default-src 'self'; script-src 'self' 'nonce-${nonce}' 'strict-dynamic'${scripts}; style-src 'self' ${styles}; ` +
    `img-src 'self' data: blob: ${LOGOS}; font-src 'self'; connect-src 'self'; object-src 'none'; frame-src 'none'; ` +
    `base-uri 'none'; ${forms}frame-ancestors 'none'`
  );
}
