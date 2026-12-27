import { Page, Part, Top } from "@/ui/heading";
import { Shape } from "../shape";

export default function Loading() {
  return (
    <Page>
      <Top title={<Shape className="h-9 w-72" />}>
        <span role="status" className="sr-only">
          Counting what you have left
        </span>
      </Top>
      <Part title="Buy a pack">
        <div className="@container max-w-[68ch]">
          <div className="grid gap-2 @min-[40rem]:grid-cols-3">
            {["first", "second", "third"].map((pack) => (
              <Shape key={pack} className="h-14 @min-[40rem]:h-26.5" />
            ))}
          </div>
        </div>
        <Shape className="mt-4 h-15 w-full rounded-lg sm:w-52" />
      </Part>
    </Page>
  );
}
