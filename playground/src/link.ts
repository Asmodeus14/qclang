// Lessons and programs in links, such as `#lesson=grover&code=...`. The program is compressed
// (deflate) and written as base64url. Browsers do not send the part after `#` to the server.

export interface Link {
  /** The id of a lesson, or null for the scratchpad. */
  lesson: string | null;
  /** Null if the link only names a lesson, or nothing at all. */
  source: string | null;
}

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

async function pack(source: string): Promise<string> {
  const bytes = new TextEncoder().encode(source);
  const packed = await pipe(bytes, new CompressionStream("deflate-raw"), Infinity);
  let binary = "";
  for (const byte of packed) binary += String.fromCharCode(byte);
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

async function unpack(text: string): Promise<string> {
  const binary = atob(text.replaceAll("-", "+").replaceAll("_", "/"));
  const packed = Uint8Array.from(binary, (c) => c.charCodeAt(0));
  const bytes = await pipe(packed, new DecompressionStream("deflate-raw"), MAX_SOURCE * 3);
  const source = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  if (source.length > MAX_SOURCE) throw new Error("the program is too long");
  return source;
}

/** The part of the address after the page, from `#` on. Empty for the scratchpad without a program. */
export async function toHash({ lesson, source }: Link): Promise<string> {
  const parts: string[] = [];
  if (lesson !== null) parts.push(`lesson=${lesson}`);
  if (source !== null) parts.push(`code=${await pack(source)}`);
  return parts.length > 0 ? `#${parts.join("&")}` : "";
}

/** Fails if the program in the link is damaged. */
export async function fromHash(hash: string): Promise<Link> {
  const parts = new URLSearchParams(hash.slice(1));
  const code = parts.get("code");
  return { lesson: parts.get("lesson"), source: code === null ? null : await unpack(code) };
}
