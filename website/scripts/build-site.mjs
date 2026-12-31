// Puts the whole site into _site/, as it is served at https://asmodeus14.github.io/qclang/: the home
// page, the documentation in docs/ and the playground in playground/. Build those two first.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { createHighlighter } from "shiki";
import themes from "../src/code-themes.mjs";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const ADDRESS = "https://asmodeus14.github.io/qclang/";
const SITE = `${ROOT}_site/`;
const DOCS = `${ROOT}website/dist/`;
const PLAYGROUND = `${ROOT}playground/dist/`;
const read = (path) => readFileSync(ROOT + path, "utf8").replaceAll("\r\n", "\n");
const escape = (text) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

for (const [folder, build] of [[DOCS, "website/"], [PLAYGROUND, "playground/"]]) {
  if (!existsSync(`${folder}index.html`)) throw new Error(`Run this first, in ${build}: npm run build`);
}

/** The first block of the README in `language`. compiler/tests/diagnostics.rs compiles that program
 * and compares the output, so the home page always shows what the compiler really says. */
function block(language, start) {
  const text = read("README.md").match(new RegExp(`^\`\`\`${language}\n(.*?)\n\`\`\`$`, "ms"))?.[1];
  if (!text?.startsWith(start)) throw new Error(`README.md: the first ${language} block does not start with "${start}"`);
  return text;
}

async function program() {
  const highlighter = await createHighlighter({ themes, langs: [JSON.parse(read("website/src/grammars/qc.json"))] });
  const html = highlighter.codeToHtml(block("rust", "fn bell("), {
    lang: "qc",
    themes: { light: "qclang-light", dark: "qclang-dark" },
    defaultColor: false,
  });
  highlighter.dispose();
  return html.match(/<code>(.*)<\/code>/s)[1];
}

/** The fonts of the documentation, so that a browser loads them only once. */
function font(name) {
  const file = readdirSync(`${DOCS}_astro`).find((file) => file.startsWith(`${name}-latin-wght-normal.`));
  if (!file) throw new Error(`The documentation has no font ${name}`);
  return `docs/_astro/${file}`;
}

const parts = {
  version: read("compiler/Cargo.toml").match(/^version = "(.+)"$/m)[1],
  font: font("atkinson-hyperlegible-next"),
  mono: font("atkinson-hyperlegible-mono"),
  mark: read("docs/assets/qclang-mark-light.svg")
    .trim()
    .replace(/<svg [^>]*>/, '<svg viewBox="0 0 64 64" width="28" height="28" aria-hidden="true">')
    .replaceAll("#111827", "currentColor"),
  program: await program(),
  output: escape(block("text", "error[promise]")).replace(/^error\[promise\]|\^+$/gm, "<b>$&</b>"),
};
const home = read("website/home/index.html").replace(/\{\{(\w+)\}\}/g, (_, name) => {
  if (!(name in parts)) throw new Error(`website/home/index.html: there is no {{${name}}}`);
  return parts[name];
});

rmSync(SITE, { recursive: true, force: true });
mkdirSync(SITE);
writeFileSync(`${SITE}index.html`, home);
cpSync(DOCS, `${SITE}docs`, { recursive: true });
cpSync(PLAYGROUND, `${SITE}playground`, { recursive: true });
// All pages share it, so it is not at an address of the documentation. See PREVIEW in astro.config.mjs.
renameSync(`${SITE}docs/og-image.png`, `${SITE}og-image.png`);
// The sitemap also lists the home page and the playground, so it belongs above all three.
for (const name of readdirSync(DOCS).filter((name) => /^sitemap-.*\.xml$/.test(name))) {
  const sitemap = readFileSync(DOCS + name, "utf8").replaceAll(`${ADDRESS}docs/sitemap-`, `${ADDRESS}sitemap-`);
  writeFileSync(SITE + name, sitemap);
  rmSync(`${SITE}docs/${name}`);
}
// GitHub Pages shows this for every address that does not exist.
cpSync(`${DOCS}404.html`, `${SITE}404.html`);
console.log(`Home page (${Math.round(home.length / 1024)} KB), documentation and playground are in _site/`);
