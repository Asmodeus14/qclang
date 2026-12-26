// Compares the WebAssembly build with a native one on every .qc file in the repository:
//
//   node wasm/build.mjs nodejs
//   node wasm/parity.mjs
//
// All text must be the same. Numbers may differ in the last digits, because sin and cos do.
import { spawnSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const TOLERANCE = 1e-12;

const here = dirname(fileURLToPath(import.meta.url));
const root = dirname(here);
const wasm = createRequire(import.meta.url)("./pkg-node/qclang_wasm.js");

const files = readdirSync(root, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile() && entry.name.endsWith(".qc"))
  .map((entry) => join(entry.parentPath ?? entry.path, entry.name))
  .filter((path) => !/[\\/](target|node_modules|\.reproduce)[\\/]/.test(path))
  .sort();

const native = spawnSync("cargo", ["run", "--quiet", "--release", "--locked", "--example", "json"], {
  cwd: here,
  input: files.join("\n"),
  encoding: "utf8",
  maxBuffer: 1 << 30,
  stdio: ["pipe", "pipe", "inherit"],
});
const expected = (native.stdout ?? "").split("\n").filter(Boolean).map(JSON.parse);
if (native.status !== 0 || files.length === 0 || expected.length !== files.length) {
  console.error(`the native build gave ${expected.length} results for ${files.length} files`);
  process.exit(1);
}

let largest = 0;

/** Where two values differ, or null. */
function difference(a, b, path) {
  if (typeof a === "number" && typeof b === "number") {
    largest = Math.max(largest, Math.abs(a - b));
    return Math.abs(a - b) <= TOLERANCE ? null : `${path}: ${a} and ${b}`;
  }
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") {
    return a === b ? null : `${path}: ${JSON.stringify(a)} and ${JSON.stringify(b)}`;
  }
  for (const key of new Set([...Object.keys(a), ...Object.keys(b)])) {
    const found = difference(a[key], b[key], `${path}.${key}`);
    if (found) return found;
  }
  return null;
}

let different = 0;
let compiled = 0;
files.forEach((path, i) => {
  const source = readFileSync(path, "utf8");
  const [check, run] = [wasm.check_and_compile(source), wasm.simulate(source)];
  compiled += check.ok;
  const found =
    difference(expected[i][0], check, "check_and_compile") ??
    difference(expected[i][1], run, "simulate");
  if (found) {
    different += 1;
    console.error(`${relative(root, path)}\n  ${found}`);
  }
});
console.log(
  `${files.length - different} of ${files.length} programs give the same result natively and in ` +
    `WebAssembly (${compiled} compile, ${files.length - compiled} do not). ` +
    `Largest difference between two numbers: ${largest.toExponential(1)}`,
);
process.exit(different ? 1 : 0);
