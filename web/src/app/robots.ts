import type { MetadataRoute } from "next";
import { SITE_URL } from "@/site/config";

/** The app's own pages say themselves that they are not to be listed, which a crawler has to read to know. */
export default function robots(): MetadataRoute.Robots {
  return { rules: { userAgent: "*", disallow: ["/api/", "/data/"] }, sitemap: `${SITE_URL}/sitemap.xml` };
}
