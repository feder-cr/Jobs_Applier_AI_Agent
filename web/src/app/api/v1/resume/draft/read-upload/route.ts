import { route } from "@/server/http";

export const POST = route(({ me }) => me.resumes.readUpload());
