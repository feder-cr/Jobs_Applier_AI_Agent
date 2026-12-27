"use client";

import { Broken } from "@/ui/broken";

export default function ErrorPage({ retry }: { error: unknown; retry: () => void }) {
  return <Broken retry={retry} />;
}
