import type { ComponentProps } from "react";

/** A resume template with an invented resume in it, as a small picture. */
export const TemplatePicture = ({ template, ...rest }: { template: string } & ComponentProps<"img">) => (
  // biome-ignore lint/performance/noImgElement: Next.js puts a style on its images, which the content policy refuses.
  <img alt="" {...rest} src={`/resume/${template}.png`} width={480} height={621} />
);
