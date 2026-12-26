// What someone has written, for each lesson and the scratchpad on its own. It stays in this browser.

const KEY = "qclang-playground";

/** `draft`: the last program. `replaced`: the ones that programs from links took the place of. */
type Kind = "draft" | "replaced" | "solved";

/** Also works without storage, which a browser can refuse, but then only until the page is closed. */
const memory = new Map<string, string | null>();

function read(kind: Kind, place: string): string | null {
  const key = `${KEY}/${kind}/${place}`;
  if (!memory.has(key)) {
    let value: string | null = null;
    try {
      value = localStorage.getItem(key);
    } catch {
      // No storage.
    }
    memory.set(key, value);
  }
  return memory.get(key)!;
}

/** Returns whether it is there after a reload. */
function write(kind: Kind, place: string, value: string | null): boolean {
  const key = `${KEY}/${kind}/${place}`;
  memory.set(key, value);
  try {
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
    return true;
  } catch {
    // No storage, or it is full.
    return false;
  }
}

export const drafts = {
  get: (place: string) => read("draft", place),
  set: (place: string, source: string | null) => write("draft", place, source),
  /** The last one is the newest. */
  replaced(place: string): string[] {
    try {
      const list: unknown = JSON.parse(read("replaced", place) ?? "[]");
      return Array.isArray(list) ? list.filter((source) => typeof source === "string") : [];
    } catch {
      return [];
    }
  },
  setReplaced: (place: string, sources: string[]) =>
    write("replaced", place, sources.length > 0 ? JSON.stringify(sources) : null),
  isSolved: (lesson: string) => read("solved", lesson) !== null,
  setSolved: (lesson: string) => write("solved", lesson, "yes"),
};
