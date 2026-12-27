import { defineRouteMiddleware } from "@astrojs/starlight/route-data";

// The logo leads to the home page of QCLang, one level above the documentation, as it does in the
// playground. "Overview" in the menu is the start of the documentation.
export const onRequest = defineRouteMiddleware(({ locals }) => {
  locals.starlightRoute.siteTitleHref = "/qclang/";
});
