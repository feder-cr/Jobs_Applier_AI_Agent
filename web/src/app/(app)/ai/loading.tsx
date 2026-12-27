import { Waiting } from "@/ui/empty";
import { Page, Part, Top } from "@/ui/heading";

export default function Loading() {
  return (
    <Page>
      <Top title="Your AI">
        <p className="min-w-0 flex-1 basis-96 text-pretty text-muted leading-snug">
          It scores jobs against your resume, fits your resume to a job and proposes answers. Finding jobs and applying
          work without one. You pay for it where you do already, and nothing extra here.
        </p>
      </Top>
      <Part title="Connected now">
        <Waiting rows={2} label="Looking at your AI" />
      </Part>
    </Page>
  );
}
