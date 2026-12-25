import type { ReactNode } from "react";

/** The three columns of what stands beside a title, the same in every part. */
export const THREE = "@xl:grid @xl:grid-cols-3 @xl:gap-x-6";

/** A part of the page under the first look: what it says on the left, and the thing itself beside it. */
export function LandingPart({
  id,
  title,
  text,
  children,
}: {
  id?: string;
  title: string;
  text?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section id={id} className="land-part border-rule border-t py-12 max-lg:-scroll-mt-10.25 lg:-scroll-mt-20 lg:py-20">
      <div>
        <h2 className="display text-d3">{title}</h2>
        {text && <div className="mt-4 max-w-[52ch] text-pretty text-muted lg:max-w-[36ch]">{text}</div>}
      </div>
      {/* What stands here goes by the room it has, which is less beside a title than under one. */}
      <div className="@container min-w-0">{children}</div>
    </section>
  );
}
