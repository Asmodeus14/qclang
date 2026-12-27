import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const compiler = fileURLToPath(new URL("../wasm/pkg/qclang_wasm_bg.wasm", import.meta.url));

export default defineConfig(() => {
  if (!existsSync(compiler)) {
    throw new Error("The compiler is not built yet. Run this first: npm run wasm");
  }
  return {
    // Relative, so that dist/ works in any folder of a site, such as /qclang/playground/ on GitHub Pages.
    base: "./",
    build: { target: "es2022", license: { fileName: "licenses.md" } },
    worker: { format: "es" },
    server: { fs: { allow: [".."] } },
  };
});
