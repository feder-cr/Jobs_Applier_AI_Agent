import { Waiting } from "@/ui/empty";
import { Page, Top } from "@/ui/heading";
import { Shape } from "./shape";

export default function Loading() {
  return (
    <Page>
      <Top title={<Shape className="h-9 w-56" />} />
      <div className="border-rule border-t">
        <Waiting label="One moment" />
      </div>
    </Page>
  );
}
