// Serves a folder at an address, as GitHub Pages does.
import { existsSync, statSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";

const TYPES = {
  ".css": "text/css",
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".json": "application/json",
  ".md": "text/markdown",
  ".svg": "image/svg+xml",
  ".txt": "text/plain",
  ".wasm": "application/wasm",
  ".woff2": "font/woff2",
};

/** The address of the page, and a function that stops the server. */
export async function serve(folder, address) {
  const root = fileURLToPath(folder);
  const server = createServer(async (request, response) => {
    const { pathname, search } = new URL(request.url, "http://localhost");
    // Without "..", which URL has already resolved.
    let file = pathname.startsWith(address) ? join(root, decodeURIComponent(pathname.slice(address.length))) : null;
    if (file && existsSync(file) && statSync(file).isDirectory()) {
      if (!pathname.endsWith("/")) return response.writeHead(301, { location: `${pathname}/${search}` }).end();
      file = join(file, "index.html");
    }
    const found = file !== null && existsSync(file);
    const shown = found ? file : join(root, "404.html");
    const body = existsSync(shown) ? await readFile(shown) : "";
    response.writeHead(found ? 200 : 404, { "content-type": TYPES[extname(shown)] ?? "application/octet-stream" });
    response.end(body);
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return {
    page: `http://127.0.0.1:${server.address().port}${address}`,
    stop: () => server.close(),
  };
}
