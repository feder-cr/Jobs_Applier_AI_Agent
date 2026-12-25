import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { myAccount, requirePerson } from "@/site/session";
import { cx } from "@/ui/cx";
import { Trouble } from "@/ui/empty";
import { SIDES } from "../../frame";
import { Pane } from "../../pane";
import { formOf, nameOf, oneOfMine } from "../../read";
import { ReviewDesk } from "./review-desk";

export async function generateMetadata({
  params,
}: PageProps<"/applications/[applicationId]/review">): Promise<Metadata> {
  const { applicationId } = await params;
  const form = await formOf(applicationId);
  if (form.ok) return { title: nameOf(form.value.application) };
  const app = await oneOfMine(applicationId);
  return { title: app.ok ? nameOf(app.value) : "Review" };
}
/** Their AI works after the answer to the press that asked for it, in the same call. */
export const maxDuration = 300;

export default async function ReviewPage({ params }: PageProps<"/applications/[applicationId]/review">) {
  const { applicationId } = await params;
  const me = await requirePerson();
  const [review, waiting, account, profile, ai] = await Promise.all([
    formOf(applicationId),
    me.applications({ status: "needs_review", limit: 100 }),
    myAccount(),
    me.profile(),
    me.ai.status(),
  ]);
  if (!review.ok) {
    if (review.code === "application_not_found" || review.code === "not_found") notFound();
    if (review.code !== "not_waiting") {
      return (
        <Pane label="Review" className="max-lg:-mb-20">
          <div className={cx(SIDES, "py-6")}>
            <Trouble message={review.message} />
          </div>
        </Pane>
      );
    }
  }
  // It no longer waits: what became of it.
  const became = review.ok ? null : await oneOfMine(applicationId);
  // The ones that close first come first.
  const next = waiting.applications
    .filter((app) => app.applicationId !== applicationId)
    .sort((a, b) => (a.reviewExpiresAt ?? "9").localeCompare(b.reviewExpiresAt ?? "9"));
  const form = review.ok ? review.value : null;
  const isMine = !form?.sentWithIt.tailored && profile.resume?.fileName === form?.sentWithIt.resumeFileName;
  return (
    <ReviewDesk
      key={applicationId}
      applicationId={applicationId}
      readId={crypto.randomUUID()}
      form={form}
      became={became?.ok ? became.value : null}
      next={next}
      left={account?.applicationsLeft.total ?? null}
      ai={ai.active !== null}
      resumeHref={isMine ? "/profile/resume.pdf" : undefined}
    />
  );
}
