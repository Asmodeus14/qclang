// Builds the WebAssembly bundle: node wasm/build.mjs [web|nodejs]
//
// `web` (the default) writes an ES module to wasm/pkg for a page or a worker, `nodejs` a CommonJS
// module to wasm/pkg-node for parity.mjs.
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, gzipSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const target = process.argv[2] ?? "web";
if (!["web", "nodejs"].includes(target)) {
  console.error(`unknown target '${target}' (expected web or nodejs)`);
  process.exit(1);
}

function run(command, args, help) {
  const { status, error } = spawnSync(command, args, { cwd: here, stdio: "inherit" });
  if (status !== 0) {
    console.error(`\n'${command}' failed${error ? `: ${error.message}` : ""}\n${help}`);
    process.exit(1);
  }
}

// The command line tool must have the same version as the library.
const lock = readFileSync(join(here, "Cargo.lock"), "utf8");
const version = lock.match(/name = "wasm-bindgen"\r?\nversion = "([^"]+)"/)[1];

run(
  "cargo",
  ["build", "--release", "--lib", "--locked", "--target", "wasm32-unknown-unknown"],
  "Is the target installed? rustup target add wasm32-unknown-unknown",
);
const built = process.env.CARGO_TARGET_DIR ?? join(here, "target");
const out = target === "web" ? "pkg" : "pkg-node";
run(
  "wasm-bindgen",
  [
    ...["--target", target, "--out-dir", out],
    ...["--remove-name-section", "--remove-producers-section"],
    join(built, "wasm32-unknown-unknown", "release", "qclang_wasm.wasm"),
  ],
  `Is the right version installed? cargo install wasm-bindgen-cli --version ${version} --locked`,
);

const bundle = readFileSync(join(here, out, "qclang_wasm_bg.wasm"));
const size = (bytes) => `${(bytes.length / 1000).toFixed(0)} kB`;
console.log(
  `wasm/${out}: ${size(bundle)}, ${size(gzipSync(bundle, { level: 9 }))} with gzip, ` +
    `${size(brotliCompressSync(bundle))} with brotli`,
);
