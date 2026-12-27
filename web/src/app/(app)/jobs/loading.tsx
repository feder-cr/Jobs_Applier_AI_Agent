import { Waiting } from "@/ui/empty";
import { Shape } from "../shape";

/** The search, the list and the job, empty and where they will be. */
export default function Loading() {
  return (
    <main id="main" className="flex flex-col lg:h-dvh">
      <div className="flex min-h-18.25 items-center gap-4 border-rule border-b px-4 lg:gap-5 lg:pl-5">
        <h1 className="display working text-d2">Looking</h1>
        <Shape className="h-9 flex-1" />
      </div>
      <div className="h-11.25 border-rule border-b" />
      <div className="lg:grid lg:min-h-0 lg:flex-1 lg:grid-cols-[clamp(23rem,34vw,32rem)_minmax(0,1fr)]">
        <div className="overflow-hidden border-rule lg:border-r">
          <div className="px-4 lg:px-5">
            <Waiting rows={7} logos label="Looking for jobs" />
          </div>
        </div>
      </div>
    </main>
  );
}
