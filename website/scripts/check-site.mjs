// Checks a folder with the finished site, as it is served at https://asmodeus14.github.io/qclang/
//
//   node website/scripts/check-site.mjs _site              every link inside the site and to this repository
//   node website/scripts/check-site.mjs _site --external   also asks all other sites
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const SITE = "https://asmodeus14.github.io/qclang/";
const REPOSITORY = /^https:\/\/github\.com\/Asmodeus14\/qclang\/(?:blob|tree|edit)\/master\/([^#?]+)/;
const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const [folder, ...options] = process.argv.slice(2);
if (!folder || !["", "docs", "playground"].every((part) => existsSync(join(folder, part, "index.html")))) {
  throw new Error("Give the folder that has the home page, docs/ and playground/");
}

const problems = [];
const external = new Map();
const decode = (text) =>
  text.replaceAll("&amp;", "&").replaceAll("&quot;", '"').replace(/&#x([0-9a-f]+);/gi, (_, n) => String.fromCodePoint(parseInt(n, 16)));

/** The addresses that a sitemap, or the list of sitemaps, has in <loc>. */
function addresses(name) {
  const path = join(folder, name);
  if (existsSync(path)) return [...readFileSync(path, "utf8").matchAll(/<loc>(.*?)<\/loc>/gs)].map((match) => decode(match[1]));
  problems.push(`${name}: missing`);
  return [];
}

/** What is wrong with the description of the project for search engines in a page, if it has one. */
function structured(name, html) {
  const blocks = [...html.matchAll(/<script\s+type="application\/ld\+json">(.*?)<\/script>/gs)];
  if (name === "index.html" && !blocks.length) problems.push(`${name}: no JSON-LD`);
  for (const [, block] of blocks) {
    try {
      JSON.parse(block);
    } catch (error) {
      problems.push(`${name}: JSON-LD: ${error.message}`);
    }
  }
}

const canonical = new Set();
const files = readdirSync(resolve(folder), { recursive: true }).map((name) => name.replaceAll("\\", "/"));
const pages = new Map(
  files
    .filter((name) => name.endsWith(".html"))
    .map((name) => {
      let html = readFileSync(join(folder, name), "utf8");
      structured(name, html);
      html = html.replace(/(<script\b[^>]*>).*?<\/script>/gs, "$1");
      if (name.endsWith("404.html")) {
        // It names itself as docs/404/, which is not an address that anyone opens.
        html = html.replace(/<link rel="canonical"[^>]*>/, "");
      } else {
        const own = SITE + name.replace(/index\.html$/, "");
        const named = [...html.matchAll(/<link\s+rel="canonical"\s+href="([^"]*)"/g)].map((match) => decode(match[1]));
        if (named.length !== 1 || named[0] !== own) problems.push(`${name}: canonical is ${named.join(", ") || "missing"}, not ${own}`);
        canonical.add(own);
      }
      const ids = [...html.matchAll(/\sid="([^"]*)"/g)].map((match) => decode(match[1]));
      // No browser loads the picture of a page, so nobody would see that it is missing.
      const pictures = [...html.matchAll(/<meta\s+property="og:image"\s+content="([^"]*)"/g)];
      if (!pictures.length) problems.push(`${name}: no og:image`);
      const links = [...html.matchAll(/\s(?:href|src)="([^"]*)"/g), ...pictures].map((match) => decode(match[1]));
      return [name, { ids: new Set(ids), links }];
    }),
);

function check(page, link) {
  const url = new URL(link, SITE + page.replace(/(^|\/)index\.html$/, "$1"));
  if (!url.href.startsWith(SITE)) {
    const path = url.href.match(REPOSITORY)?.[1];
    if (path) return existsSync(ROOT + decodeURIComponent(path)) ? null : "not in this repository";
    if (/^https?:$/.test(url.protocol)) external.set(url.href.split("#")[0], page);
    return null;
  }
  let file = decodeURIComponent(url.pathname.slice(new URL(SITE).pathname.length));
  const path = join(folder, file);
  if (!existsSync(path)) return "no such page";
  if (statSync(path).isDirectory()) {
    if (file && !file.endsWith("/")) return "needs a slash at the end";
    file += "index.html";
    if (!files.includes(file)) return "no such page";
  }
  const anchor = decodeURIComponent(url.hash.slice(1));
  // The playground keeps a program behind the #.
  if (anchor && !file.startsWith("playground/") && !pages.get(file)?.ids.has(anchor)) return "no such heading";
  return null;
}

let count = 0;
for (const [page, { links }] of pages) {
  for (const link of links) {
    count++;
    const problem = check(page, link);
    if (problem) problems.push(`${page}: ${link}: ${problem}`);
  }
}

// Every page can be found by search and from the menu.
const documentation = [...pages.keys()].filter((name) => /^docs\/.*index\.html$/.test(name));
const menu = pages.get("docs/index.html").links;
for (const page of documentation) {
  const address = `/qclang/${page.replace(/index\.html$/, "")}`;
  if (!menu.includes(address)) problems.push(`${page}: not in the menu`);
}

// The sitemap has every page once, at the address that the page itself names.
const listed = addresses("sitemap-index.xml").flatMap((address) => {
  if (/^sitemap-\d+\.xml$/.test(address.replace(SITE, "")) && address.startsWith(SITE)) return addresses(address.slice(SITE.length));
  problems.push(`sitemap-index.xml: ${address}: not a sitemap of ${SITE}`);
  return [];
});
if (!existsSync(join(folder, "sitemap-0.xml"))) problems.push("sitemap-0.xml: missing");
for (const address of new Set(listed)) if (!canonical.has(address)) problems.push(`sitemap: ${address}: no page has this address`);
for (const address of canonical) {
  const times = listed.filter((other) => other === address).length;
  if (times !== 1) problems.push(`sitemap: ${address}: listed ${times} times`);
}

const search = join(folder, "docs/pagefind/pagefind-entry.json");
const found = existsSync(search) ? Object.values(JSON.parse(readFileSync(search, "utf8")).languages) : [];
const indexed = found.reduce((sum, language) => sum + language.page_count, 0);
if (indexed !== documentation.length) problems.push(`the search index has ${indexed} of ${documentation.length} pages`);

console.log(`${pages.size} pages, ${count} links, ${indexed} pages in the search index, ${listed.length} in the sitemap`);

if (options.includes("--external")) {
  const ask = async ([address, page]) => {
    let answer;
    for (let attempt = 0; attempt < 4; attempt++) {
      try {
        const response = await fetch(address, { signal: AbortSignal.timeout(20_000) });
        await response.body?.cancel();
        answer = response.status;
        if (response.ok) return;
      } catch (error) {
        answer = error.cause?.code ?? error.name;
      }
    }
    problems.push(`${page}: ${address}: ${answer}`);
  };
  const queue = [...external];
  await Promise.all(Array.from({ length: 8 }, async () => { while (queue.length) await ask(queue.shift()); }));
  console.log(`${external.size} addresses on other sites`);
}

for (const problem of problems) console.error(problem);
if (problems.length) process.exitCode = 1;
