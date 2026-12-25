import { publicApi } from "@/server/api";
import { publicRoute } from "@/server/http";

export const GET = publicRoute(() => publicApi.offer());
