import { pdfFor } from "@/site/pdf";

export const GET = () => pdfFor((me) => me.getResume());
