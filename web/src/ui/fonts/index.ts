import localFont from "next/font/local";

// Only these come with the page. The other letters are in globals.css and load when a name needs them.
export const sans = localFont({
  src: "./hedvig-sans-latin.woff2",
  weight: "400",
  variable: "--font-latin",
  adjustFontFallback: false,
});

export const serif = localFont({
  src: "./hedvig-serif-latin.woff2",
  weight: "400",
  variable: "--font-titles",
  adjustFontFallback: false,
});

export const mono = localFont({
  src: "./hyperlegible-mono-latin.woff2",
  weight: "200 800",
  variable: "--font-code",
  adjustFontFallback: false,
  preload: false,
});
