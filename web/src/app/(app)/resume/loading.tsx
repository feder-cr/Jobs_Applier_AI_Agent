import { Waiting } from "@/ui/empty";
import { Top } from "@/ui/heading";
import { Shape } from "../shape";

/** The writing and the paper, empty and where they will be. */
export default function Loading() {
  return (
    <main id="main" className="lg:grid lg:grid-cols-2 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.15fr)]">
      <div className="px-4 pb-24 lg:pr-8 lg:pl-5">
        <Top title="Resume" />
        <Shape className="mb-5 h-10 w-full" />
        <div className="border-rule border-t">
          <Waiting label="Reading your resume" />
        </div>
      </div>
      <div className="h-dvh border-rule border-l px-6 pt-31.5 max-lg:hidden">
        <div className="sheet mx-auto h-full max-w-[52rem] rounded-b-none border border-rule border-b-0" />
      </div>
    </main>
  );
}
