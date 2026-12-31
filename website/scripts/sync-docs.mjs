// Copies docs/ into src/content/docs/, in the form that Starlight needs. Runs before every build.
//
// The pages in docs/ are the only source. They stay plain Markdown that reads well on GitHub, and
// the copies are not in git.
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, posix } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import results from "../src/search-results.mjs";

export const BASE = "/qclang/docs/";
const GITHUB = "https://github.com/Asmodeus14/qclang";
const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const OUT = fileURLToPath(new URL("../src/content/docs/", import.meta.url));
const PUBLIC = fileURLToPath(new URL("../public/", import.meta.url));
const CACHE = fileURLToPath(new URL("../node_modules/.astro/data-store.json", import.meta.url));

/** `docs/development/NEXT_STEPS.md` is the page `development/next-steps`, and a README an index. */
export function slug(path) {
  const name = path.replace(/^docs\//, "").replace(/\.md$/, "").toLowerCase().replaceAll("_", "-");
  return name.replace(/(^|\/)readme$/, "$1index");
}

/** Where a link of the page `from` leads on the site. A link to nothing stops the build. */
export function resolve(target, from, image = false) {
  if (/^([a-z][a-z+.-]*:|#)/i.test(target)) return target;
  const [path, anchor] = target.split("#");
  const file = posix.join(posix.dirname(from), path).replace(/\/$/, "");
  if (file.startsWith("../") || !existsSync(ROOT + file)) throw new Error(`${from}: no such file: ${target}`);
  if (image) return target; // docs/assets/ is copied along with the pages.
  const hash = anchor ? `#${anchor}` : "";
  if (/^docs\/.*\.md$/.test(file)) return BASE + `${slug(file)}/`.replace(/(^|\/)index\/$/, "$1") + hash;
  return `${GITHUB}/${statSync(ROOT + file).isDirectory() ? "tree" : "blob"}/master/${file}${hash}`;
}

const plain = (text) =>
  text
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[`*]/g, "")
    .replace(/\s+/g, " ")
    .trim();

/** The notice at the top of a page, such as "Historical document", or else its first paragraph. Ends
 * with the last sentence that fits into 160 characters. */
function describe(body) {
  const lead = body
    .replace(/^```.*?^```$/gms, "")
    .split(/\n{2,}/)
    .find((block) => /^(> |[A-Za-z`*[])/.test(block) && !/^[*-] /.test(block));
  const text = plain((lead ?? "").replace(/^> ?/gm, ""));
  // What follows a colon at the end is not part of the description.
  if (text.length <= 160) return text.replace(/(?<=[.!?]) [^.!?]*:$/, "").replace(/:$/, ".");
  const cut = text.slice(0, 160);
  const sentence = cut.match(/^.*[.!?](?= )/)?.[0];
  return sentence ?? `${cut.slice(0, 159).replace(/[\s,;:]+\S*$/, "")}…`;
}

/** One page of docs/ as a page of the site. */
export function convert(source, from) {
  const [, own = "", text] = source.replaceAll("\r\n", "\n").match(/^(?:---\n(.*?)^---\n)?(.*)$/ms);
  const heading = text.match(/^# (.+)\n/m);
  if (!heading) throw new Error(`${from}: no "# Title"`);
  // Starlight writes the title itself.
  const body = text.replace(heading[0], "").trimStart();

  let fence = null;
  const lines = body.split("\n").map((line) => {
    const mark = line.match(/^\s*(```+)/)?.[1];
    if (mark && fence === null) {
      fence = mark;
      // GitHub does not know QCLang, so the pages call it Rust, which looks nearly right there.
      // Write real Rust as ```rs.
      return line.replace(/```rust\b/, "```qc");
    }
    if (mark === fence && mark) fence = null;
    if (fence !== null || mark) return line;
    return line.replace(
      /(`+)(?:(?!\1).)+\1(?!`)|(!?)(\[(?:[^[\]]|\[[^\]]*\])*\]\()([^)\s]+)/g,
      (all, code, image, label, target) => (code ? all : image + label + resolve(target, from, image === "!")),
    );
  });
  if (fence !== null) throw new Error(`${from}: a code block is not closed`);

  const title = plain(heading[1]);
  const [result, description] = results[slug(from)] ?? [`QCLang — ${title}`, describe(body)];
  const fields = {
    title,
    description,
    editUrl: `${GITHUB}/edit/master/${from}`,
    head: [{ tag: "title", content: result }],
  };
  const added = Object.entries(fields)
    .filter(([key, value]) => value && !new RegExp(`^${key}:`, "m").test(own))
    .map(([key, value]) => `${key}: ${JSON.stringify(value)}\n`);
  return `---\n${own}${added.join("")}---\n\n${lines.join("\n")}`;
}

function sync() {
  const files = readdirSync(`${ROOT}docs`, { recursive: true })
    .map((name) => `docs/${name.replaceAll("\\", "/")}`)
    .filter((name) => name.endsWith(".md"));
  const pages = new Set(files.map(slug));
  const old = Object.keys(results).filter((page) => !pages.has(page));
  if (old.length) throw new Error(`src/search-results.mjs: no such page: ${old.join(", ")}`);
  rmSync(OUT, { recursive: true, force: true });
  // Astro keeps finished pages here, also after a change to the colours of code. They would then ask
  // for a stylesheet that no longer exists.
  rmSync(CACHE, { force: true });
  for (const from of files) {
    const to = `${OUT}${slug(from)}.md`;
    mkdirSync(dirname(to), { recursive: true });
    writeFileSync(to, convert(readFileSync(ROOT + from, "utf8"), from));
  }
  cpSync(`${ROOT}docs/assets`, `${OUT}assets`, { recursive: true });
  mkdirSync(PUBLIC, { recursive: true });
  cpSync(`${ROOT}docs/assets/favicon.svg`, `${PUBLIC}favicon.svg`);
  console.log(`Copied ${files.length} pages from docs/`);
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) sync();
