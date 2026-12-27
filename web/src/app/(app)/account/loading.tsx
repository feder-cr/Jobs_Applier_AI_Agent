import { Waiting } from "@/ui/empty";
import { Page, Part, Top } from "@/ui/heading";
import { Shape } from "../shape";

export default function Loading() {
  return (
    <Page>
      <Top title="Account">
        <Shape className="h-6 w-80" />
      </Top>
      <Part title="Signed in as you" hint="Everything that can use AIHawk as you. Sign out what you do not know.">
        <Waiting rows={3} label="Reading your account" />
      </Part>
      <Part title="Your data">
        <Shape className="h-24 w-xl" />
      </Part>
    </Page>
  );
}
