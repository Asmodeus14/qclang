import "@fontsource-variable/atkinson-hyperlegible-next/wght.css";
import "@fontsource-variable/atkinson-hyperlegible-mono/wght.css";
import "./style.css";
import { Compiler } from "./compiler";
import { button, h } from "./dom";
import { drafts } from "./drafts";
import { Editor } from "./editor";
import { LESSONS, clean, solves } from "./lessons";
import type { Lesson } from "./lessons";
import { lessonNews, showLesson, showPlaces, showSolution } from "./lessonview";
import { MAX_SOURCE, fromHash, toHash } from "./link";
import type { Link } from "./link";
import { marks, showQasm, showResult, verdict } from "./results";
import type { Run } from "./results";
import example from "./starter.qc?raw";

const find = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const runButton = find<HTMLButtonElement>("run");
const resetButton = find<HTMLButtonElement>("reset");
const shareButton = find<HTMLButtonElement>("share");
const notice = find("notice");

const EXAMPLE = clean(example);
/** The title from index.html, for when no lesson is open. */
const TITLE = document.title;
const apple = /Mac|iPhone|iPad/.test(navigator.platform);
const compiler = new Compiler();

// Where we are: a lesson, or the scratchpad (null).

let lesson: Lesson | null = null;
/** The name of the place for drafts and in the history of the browser. */
const name = (place: Lesson | null) => place?.id ?? "scratchpad";
/** The program that a place starts with, and that Reset brings back. */
const original = (place: Lesson | null) => place?.start ?? EXAMPLE;
/** Programs from links that have not been changed yet. Until then the drafts stay as they are. */
const visiting = new Map<string, string>();
const program = (place: Lesson | null) => visiting.get(name(place)) ?? drafts.get(name(place)) ?? original(place);

// Running

let run: Run | null = null;

function show(): void {
  if (!run) return;
  const stale = run.source !== editor.source;
  const news = lesson && run.check?.ok ? lessonNews(lesson, solves(lesson, run.check), go) : null;
  showResult(find("result"), run, stale, { select: (start, end) => editor.select(start, end), run: start }, news);
  showQasm(find("qasm"), run, stale, (text, from) => void copy(text, from, "Copy", "Select the code and copy it yourself."));
}

function drawRunButton(): void {
  const going = run !== null && run.end === null;
  runButton.classList.toggle("going", going);
  runButton.replaceChildren(going ? "Stop" : "Run", going ? "" : h("kbd", {}, apple ? "⌘ Enter" : "Ctrl Enter"));
}

function start(): void {
  const source = editor.begin();
  const current: Run = { source, check: null, simulation: null, end: null };
  // Leave the last result on the page for a moment: most runs take a few milliseconds.
  let slow = false;
  const wait = setTimeout(() => {
    slow = true;
    if (run === current) show();
  }, 150);
  run = current;
  drawRunButton();
  void compiler.run(source, {
    check(result) {
      current.check = result;
      editor.mark(marks(result));
      if (lesson && !drafts.isSolved(lesson.id) && solves(lesson, result)) {
        drafts.setSolved(lesson.id);
        drawPlaces();
      }
      if (slow) show();
    },
    simulation(result) {
      current.simulation = result;
    },
    end(end) {
      clearTimeout(wait);
      current.end = end;
      if (run !== current) return;
      // The marks of an earlier run would look like the answer to this one.
      if (!current.check) editor.mark([]);
      show();
      drawRunButton();
      const complete = lesson && current.check && solves(lesson, current.check);
      find("heard").textContent = verdict(current).text + (complete ? ". Lesson complete" : "");
    },
  });
}

// Messages above the editor

let closing = 0;
/** One line, with something to do about it if there is. It goes away by itself unless it `stays`. */
function tell(text: string, action?: { name: string; run(): void }, stays?: { closed(): void }): void {
  const close = () => notice.replaceChildren();
  clearTimeout(closing);
  notice.replaceChildren(
    h("p", {}, text),
    action
      ? button("", action.name, () => {
          close();
          action.run();
        })
      : "",
    button("", "Close", () => {
      close();
      stays?.closed();
    }),
  );
  if (!stays) closing = window.setTimeout(close, 12_000);
}

/** Offer the program that one from a link has taken the place of. */
function tellReplaced(text = "A program from a link took the place of yours."): void {
  const at = name(lesson);
  const older = drafts.replaced(at);
  const mine = (visiting.has(at) ? drafts.get(at) : null) ?? older.at(-1);
  if (mine === undefined) return;
  const bringBack = () => {
    // Until the program from the link is changed, mine is still the draft.
    if (!visiting.delete(at)) drafts.setReplaced(at, older.slice(0, -1));
    editor.source = mine;
    start();
    void save();
    tellReplaced("There is an older program of yours too.");
  };
  tell(text, { name: "Bring mine back", run: bringBack }, { closed: () => drafts.setReplaced(at, []) });
}

async function copy(text: string, from: HTMLButtonElement, name: string, otherwise: string): Promise<void> {
  try {
    // There is no clipboard at all on a page without https.
    await navigator.clipboard.writeText(text);
    from.textContent = "Copied";
    setTimeout(() => (from.textContent = name), 1500);
  } catch {
    tell(`The browser did not allow copying. ${otherwise}`);
  }
}

// The address always names the lesson and holds its program, so that a reload or a link shows the same.

let saving = 0;
/** What the address holds, or null while it is behind. */
let saved: { lesson: Lesson | null; source: string } | null = null;

/** The address of a place without its program. */
const bare = (place: Lesson | null) => (place ? `#lesson=${place.id}` : location.pathname + location.search);

async function save(): Promise<void> {
  clearTimeout(saving);
  const [at, source] = [lesson, editor.source];
  // Without a program in the address, a reload shows the draft.
  const short = source === original(at) || source.length > MAX_SOURCE;
  const hash = await toHash({ lesson: at?.id ?? null, source: short ? null : source });
  if (at !== lesson || source !== editor.source) return;
  history.replaceState({ place: name(at) }, "", hash || bare(at));
  saved = { lesson: at, source };
}

function changed(): void {
  const { source } = editor;
  const at = name(lesson);
  if (visiting.delete(at)) {
    // Now the program from the link is a draft too, and takes the place of the last one.
    drafts.setReplaced(at, [...drafts.replaced(at), drafts.get(at) ?? original(lesson)]);
  }
  const stored = drafts.set(at, source === original(lesson) ? null : source);
  drawResetButton();
  // An old program in the address would come back if someone reloads now. Without one, the draft does.
  if (saved && stored) history.replaceState({ place: at }, "", bare(lesson));
  saved = null;
  clearTimeout(saving);
  saving = window.setTimeout(() => void save(), 500);
  for (const line of document.querySelectorAll<HTMLElement>(".stale")) line.hidden = run?.source === source;
}

function drawResetButton(): void {
  resetButton.textContent = lesson ? "Reset lesson" : "Reset";
  resetButton.disabled = editor.source === original(lesson);
}

// Going from one place to another

let solutionShown = false;

function drawPlaces(): void {
  showPlaces(find("places"), lesson, ({ id }) => drafts.isSolved(id), go);
}

function drawLesson(): void {
  document.title = lesson ? `${lesson.title} - QCLang playground` : TITLE;
  showLesson(find("lesson"), lesson, { shown: solutionShown, toggle: () => showOrHideSolution(!solutionShown) });
}

function showOrHideSolution(shown: boolean): void {
  if (shown === solutionShown || !lesson) return;
  solutionShown = shown;
  drawLesson();
  find("toggle-solution").focus({ preventScroll: true });
  find("tab-solution").hidden = !shown;
  if (shown) {
    showSolution(find("solution"), lesson, () => {
      put(lesson!.solution, "The solution is in the editor.");
      choose(find("tab-result"));
    });
    choose(find("tab-solution"));
    showOutput();
  } else if (!find("solution").hidden) choose(find("tab-result"));
}

/** Show the program of the place that `lesson` now is. */
function arrive(): void {
  solutionShown = false;
  find("tab-solution").hidden = true;
  if (!find("solution").hidden) choose(find("tab-result"));
  notice.replaceChildren();
  editor.open(name(lesson), program(lesson));
  drawPlaces();
  drawLesson();
  drawResetButton();
  tellReplaced();
  start();
  void save();
}

/** Open a lesson or the scratchpad, with the program that was there last. */
function go(place: Lesson | null): void {
  if (place === lesson) return;
  lesson = place;
  history.pushState({ place: name(place) }, "", bare(place));
  arrive();
  // The button that led here may be gone, or far down on a small screen.
  find("places").querySelector<HTMLElement>("[aria-current]")!.focus({ preventScroll: true });
  scrollTo(0, 0);
}

/** Read the address. Returns what is wrong with it. */
async function readAddress(): Promise<string | null> {
  let link: Link = { lesson: null, source: null };
  let wrong: string | null = null;
  try {
    link = await fromHash(location.hash);
  } catch {
    wrong = "The program in this link is damaged or incomplete, so it cannot be shown.";
  }
  lesson = LESSONS.find(({ id }) => id === link.lesson) ?? null;
  if (link.lesson !== null && !lesson) wrong = "There is no such lesson, so this is the scratchpad.";
  const at = name(lesson);
  visiting.delete(at);
  if (link.source !== null) {
    const source = clean(link.source);
    const mine = drafts.get(at);
    if (mine === null) drafts.set(at, source === original(lesson) ? null : source);
    else if (mine !== source) visiting.set(at, source);
  }
  return wrong;
}

const wrong = await readAddress();
const editor = new Editor(find("editor"), name(lesson), program(lesson), { run: start, change: changed });
arrive();
if (wrong) tell(wrong);

// Someone opened another link in this tab.
addEventListener("hashchange", async () => {
  // Back and Forward come here too, but they have a state.
  if (history.state) return;
  const wrong = await readAddress();
  arrive();
  if (wrong) tell(wrong);
});

// Back and Forward between places that were open before: with the drafts, which can be newer.
addEventListener("popstate", ({ state }: PopStateEvent) => {
  if (!state) return;
  lesson = LESSONS.find(({ id }) => id === state.place) ?? null;
  arrive();
});

// The buttons

/** On a small screen the result is below the code. */
function showOutput(): void {
  if (matchMedia("(max-width: 820px)").matches) find("output").scrollIntoView();
}

runButton.addEventListener("click", () => {
  if (run && run.end === null) {
    compiler.stop();
    return;
  }
  start();
  showOutput();
});

/** Put another program in the editor, with a way back. */
function put(source: string, text: string): void {
  const before = editor.source;
  editor.source = source;
  start();
  void save();
  tell(text, {
    name: "Undo",
    run() {
      editor.source = before;
      start();
    },
  });
}

resetButton.addEventListener("click", () => {
  put(original(lesson), lesson ? "The lesson is back at its start." : "The example is back.");
});

shareButton.addEventListener("click", async () => {
  if (editor.source.length > MAX_SOURCE) {
    tell("This program is too long for a link.");
    return;
  }
  // Safari only allows copying at once, so wait only if the address is behind.
  if (saved?.lesson !== lesson || saved.source !== editor.source) await save();
  await copy(location.href, shareButton, "Copy link", "The link is in the address bar.");
});

// The tabs of the result

const tabs = ["tab-result", "tab-qasm", "tab-solution"].map((id) => find(id));

function choose(tab: HTMLElement): void {
  for (const other of tabs) {
    const chosen = other === tab;
    other.setAttribute("aria-selected", String(chosen));
    other.tabIndex = chosen ? 0 : -1;
    find(other.getAttribute("aria-controls")!).hidden = !chosen;
  }
}

for (const tab of tabs) {
  tab.addEventListener("click", () => choose(tab));
  tab.addEventListener("keydown", (event) => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!step) return;
    const visible = tabs.filter((other) => !other.hidden);
    const next = visible[(visible.indexOf(tab) + step + visible.length) % visible.length]!;
    choose(next);
    next.focus();
  });
}
