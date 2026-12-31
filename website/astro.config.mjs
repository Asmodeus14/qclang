// @ts-check
import { readFileSync } from "node:fs";
import sitemap from "@astrojs/sitemap";
import starlight from "@astrojs/starlight";
import { defineConfig } from "astro/config";
import codeThemes from "./src/code-themes.mjs";

const REPOSITORY = "https://github.com/Asmodeus14/qclang";
// The picture that a link to the site shows. The same tags are in home/index.html and in
// ../playground/index.html, and scripts/build-site.mjs puts the file at this address.
const PREVIEW = {
  "og:image": "https://asmodeus14.github.io/qclang/og-image.png",
  "og:image:width": "1280",
  "og:image:height": "640",
  "og:image:alt":
    "QCLang: a quantum programming language with compile-time promise checks. Below, the compiler reports that a function does not do what it promises.",
};
const grammar = (/** @type {string} */ name) =>
  JSON.parse(readFileSync(new URL(`./src/grammars/${name}.json`, import.meta.url), "utf8"));

export default defineConfig({
  site: "https://asmodeus14.github.io",
  base: "/qclang/docs",
  // GitHub Pages serves folders, and redirects an address without the slash.
  trailingSlash: "always",
  integrations: [
    // The home page and the playground are not made by Astro. scripts/build-site.mjs moves the
    // sitemap to /qclang/, because it may only list addresses below its own folder.
    sitemap({ customPages: ["https://asmodeus14.github.io/qclang/", "https://asmodeus14.github.io/qclang/playground/"] }),
    starlight({
      title: "QCLang",
      logo: {
        light: "../docs/assets/qclang-mark-light.svg",
        dark: "../docs/assets/qclang-mark-dark.svg",
        alt: "",
      },
      favicon: "/favicon.svg",
      head: [
        { tag: "link", attrs: { rel: "sitemap", href: "/qclang/sitemap-index.xml" } },
        ...Object.entries(PREVIEW).map(([property, content]) => ({ tag: "meta", attrs: { property, content } })),
      ],
      routeMiddleware: "./src/route-data.mjs",
      customCss: [
        "@fontsource-variable/atkinson-hyperlegible-next/wght.css",
        "@fontsource-variable/atkinson-hyperlegible-mono/wght.css",
        "./src/styles/custom.css",
      ],
      components: {
        SocialIcons: "./src/components/HeaderLinks.astro",
        ThemeProvider: "./src/components/ThemeProvider.astro",
        ThemeSelect: "./src/components/ThemeSelect.astro",
      },
      expressiveCode: {
        themes: codeThemes,
        useStarlightUiThemeColors: false,
        defaultProps: { frame: "none" },
        shiki: { langs: [grammar("qc"), grammar("qasm")] },
        styleOverrides: {
          borderColor: "var(--sl-color-hairline)",
          borderRadius: "4px",
          frames: { frameBoxShadowCssValue: "none" },
        },
      },
      // scripts/check-site.mjs fails when a page of docs/ is missing here.
      sidebar: [
        {
          label: "Start",
          items: [
            { label: "Overview", slug: "index" },
            { label: "Quickstart", slug: "getting-started/quickstart" },
            { label: "Installation", slug: "getting-started/installation" },
            { label: "Your first quantum program", slug: "getting-started/first-quantum-program" },
          ],
        },
        {
          label: "Language guide",
          items: [
            { label: "Syntax", slug: "language/syntax" },
            { label: "Promises", slug: "language/promises" },
            { label: "Affine ownership", slug: "language/affine-ownership" },
            { label: "Type system", slug: "language/type-system" },
            { label: "Classical control flow", slug: "language/classical-control-flow" },
            { label: "Quantum operations", slug: "language/quantum-operations" },
            { label: "Modules", slug: "language/modules" },
            { label: "The library std", slug: "language/standard-library" },
            { label: "OpenQASM 3 output", slug: "compiler/code-generation" },
          ],
        },
        {
          label: "CLI and backends",
          items: [
            { label: "Commands", slug: "cli/commands" },
            { label: "Configuration and exit codes", slug: "cli/configuration" },
            { label: "Execution model", slug: "runtime/execution-model" },
            { label: "Execution providers", slug: "runtime/runtime-architecture" },
            { label: "QCLang for Qiskit users", slug: "runtime/qiskit" },
            { label: "IBM Quantum (untested on hardware)", slug: "runtime/ibm-quantum" },
          ],
        },
        {
          label: "Benchmarks and related work",
          items: [
            { label: "Bug contest results", link: `${REPOSITORY}/blob/master/benchmarks/stage3/RESULTS.md` },
            { label: "Related work", slug: "related-work" },
            { label: "Implementation status", slug: "development/implementation-status" },
          ],
        },
        {
          label: "Contributing and project",
          items: [
            { label: "Contributor guide", slug: "development/contributing" },
            { label: "Testing", slug: "development/testing" },
            { label: "Roadmap", slug: "development/roadmap" },
            { label: "Next steps", slug: "development/next-steps" },
            { label: "RFC: modules and std", slug: "development/rfc-stdlib-and-modules" },
            { label: "RFC: QCLang 1.0", slug: "development/rfc-standalone-v1-architecture" },
            { label: "Changelog", link: `${REPOSITORY}/blob/master/CHANGELOG.md` },
            { label: "Security policy", link: `${REPOSITORY}/blob/master/SECURITY.md` },
            {
              label: "Inside the compiler",
              collapsed: true,
              items: [
                { label: "Architecture", slug: "compiler/architecture" },
                { label: "Compilation pipeline", slug: "compiler/compilation-pipeline" },
                { label: "Intermediate representation", slug: "compiler/intermediate-representation" },
                { label: "Optimization", slug: "compiler/optimization" },
                { label: "Quantum semantics", slug: "research/quantum-semantics" },
                { label: "Design decisions", slug: "research/design-decisions" },
              ],
            },
            {
              label: "History",
              collapsed: true,
              items: [
                { label: "Audit of November 2026", slug: "development/initial-audit" },
                { label: "Report of November 2026", slug: "development/final-report" },
              ],
            },
          ],
        },
      ],
    }),
  ],
});
