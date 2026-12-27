"use client";

import { useState } from "react";
import { initials } from "@/site/words";
import { cx } from "./cx";

interface Props {
  company: string;
  /** Where the picture is, or null. */
  logo: string | null;
  className?: string;
}

/** The company's logo, and its first letters until it is here or when there is none. The name always stands beside it. */
export const CompanyLogo = (props: Props) => <Tile key={props.logo} {...props} />;

function Tile({ company, logo, className }: Props) {
  const [here, setHere] = useState(false);
  return (
    <span
      aria-hidden="true"
      className={cx(
        "relative grid shrink-0 select-none place-items-center overflow-hidden rounded-lg border border-rule bg-hover text-muted [:where(&)]:size-10",
        className,
      )}
    >
      {initials(company)}
      {logo && (
        // On white in dark mode too: that is what logos are drawn for.
        // biome-ignore lint/performance/noImgElement: it is small already, and its service wants to be asked directly
        <img
          // One that came before the page was awake does not say so any more.
          ref={(image) => {
            if (image?.complete) image.decode().then(() => setHere(true), String);
          }}
          src={logo}
          alt=""
          referrerPolicy="origin"
          loading="lazy"
          decoding="async"
          onLoad={() => setHere(true)}
          className={cx(
            "absolute inset-0 size-full bg-[#fff] object-contain p-1 transition-opacity duration-200",
            !here && "opacity-0",
          )}
        />
      )}
    </span>
  );
}
