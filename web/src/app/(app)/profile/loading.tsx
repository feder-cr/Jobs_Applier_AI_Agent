import { Page, Part, Top } from "@/ui/heading";
import { Shape } from "../shape";

const FIELDS = ["first", "last", "email", "phone", "country", "postal", "city", "state", "linkedin"];

export default function Loading() {
  return (
    <Page>
      <Top title="Profile">
        <p className="text-muted">What goes into every application. Change it whenever you like.</p>
      </Top>
      <span role="status" className="sr-only">
        Reading your profile
      </span>
      <Part title="Resume" hint="It goes along with every application.">
        <Shape className="h-12 w-60" />
      </Part>
      <Part title="Details" hint="What every company’s form asks for.">
        <div className="grid grid-cols-2 gap-x-4 gap-y-4 xl:grid-cols-3">
          {FIELDS.map((field) => (
            <Shape key={field} className="mt-7.5 h-11" />
          ))}
        </div>
      </Part>
      <Part title="What you look for" hint="The search that Jobs opens with.">
        <Shape className="h-24" />
      </Part>
    </Page>
  );
}
