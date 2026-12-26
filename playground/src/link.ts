// Programs in links: `#code=` and the source, compressed (deflate) and written as base64url.
// The part after `#` never leaves the browser, so nobody else sees the program.

const KEY = "#code=";

/** In UTF-16 units. A longer program does not get a link, and a longer link is not opened. */
export const MAX_SOURCE = 50_000;

async function pipe(bytes: Uint8Array<ArrayBuffer>, through: GenericTransformStream, max: number) {
  const reader = new Blob([bytes]).stream().pipeThrough(through).getReader();
  const parts: Uint8Array<ArrayBuffer>[] = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > max) {
      await reader.cancel();
      throw new Error("the program is too long");
    }
    parts.push(value);
  }
  return new Uint8Array(await new Blob(parts).arrayBuffer());
}

export async function toHash(source: string): Promise<string> {
  const bytes = new TextEncoder().encode(source);
  const packed = await pipe(bytes, new CompressionStream("deflate-raw"), Infinity);
  let binary = "";
  for (const byte of packed) binary += String.fromCharCode(byte);
  const text = btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
  return KEY + text;
}

/** The program in a link, or null if there is none. Fails if the link is damaged. */
export async function fromHash(hash: string): Promise<string | null> {
  if (!hash.startsWith(KEY)) return null;
  const text = hash.slice(KEY.length).replaceAll("-", "+").replaceAll("_", "/");
  const packed = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
  const bytes = await pipe(packed, new DecompressionStream("deflate-raw"), MAX_SOURCE * 3);
  const source = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  if (source.length > MAX_SOURCE) throw new Error("the program is too long");
  return source;
}
