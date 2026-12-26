// Serves dist/ in the folder /qclang/, as GitHub Pages does.
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname } from "node:path";
import { fileURLToPath } from "node:url";

const DIST = new URL("../dist/", import.meta.url);
const TYPES = {
  ".css": "text/css",
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".md": "text/markdown",
  ".svg": "image/svg+xml",
  ".txt": "text/plain",
  ".wasm": "application/wasm",
  ".woff2": "font/woff2",
};

/** The address of the page, and a function that stops the server. */
export async function serve() {
  const server = createServer(async (request, response) => {
    const { pathname } = new URL(request.url, "http://localhost");
    const name = pathname.replace(/^\/qclang\/(index\.html)?$/, "/qclang/index.html");
    const file = new URL(name.replace(/^\/qclang\//, ""), DIST);
    try {
      if (!name.startsWith("/qclang/") || !file.href.startsWith(DIST.href)) throw new Error();
      const body = await readFile(fileURLToPath(file));
      response.writeHead(200, { "content-type": TYPES[extname(name)] ?? "application/octet-stream" });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  return {
    page: `http://127.0.0.1:${server.address().port}/qclang/`,
    stop: () => server.close(),
  };
}
