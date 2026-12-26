import "@fontsource-variable/atkinson-hyperlegible-next/wght.css";
import "@fontsource-variable/atkinson-hyperlegible-mono/wght.css";
import "./style.css";
import { Compiler } from "./compiler";
import { button, h } from "./dom";
import { Editor } from "./editor";
import { MAX_SOURCE, fromHash, toHash } from "./link";
import { marks, showQasm, showResult, verdict } from "./results";
import type { Run } from "./results";
import STARTER from "./starter.qc?raw";

const find = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const [runButton, resetButton, shareButton] = ["run", "reset", "share"].map((id) => find<HTMLButtonElement>(id)) as [
  HTMLButtonElement,
  HTMLButtonElement,
  HTMLButtonElement,
];
const [resultPanel, qasmPanel, notice] = ["result", "qasm", "notice"].map((id) => find(id)) as [
  HTMLElement,
  HTMLElement,
  HTMLElement,
];

const apple = /Mac|iPhone|iPad/.test(navigator.platform);
const compiler = new Compiler();
let run: Run | null = null;

/** The compiler sees the same line ends on every system. */
const clean = (source: string) => source.replace(/\r\n?/g, "\n");

function show(): void {
  if (!run) return;
  const stale = run.source !== editor.source;
  showResult(resultPanel, run, stale, { select: (start, end) => editor.select(start, end), run: start });
  showQasm(qasmPanel, run, stale, (text, from) => void copy(text, from, "Copy", "Select the code and copy it yourself."));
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
      find("heard").textContent = verdict(current).text;
    },
  });
}

let closing = 0;
/** One line above the editor, with something to do about it if there is. */
function tell(text: string, action?: { name: string; run(): void }): void {
  clearTimeout(closing);
  const close = () => notice.replaceChildren();
  notice.replaceChildren(
    h("p", {}, text),
    action
      ? button("", action.name, () => {
          close();
          action.run();
        })
      : "",
    button("", "Close", close),
  );
  closing = window.setTimeout(close, 12_000);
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

// The address always holds the current program, so that it survives a reload.
let saving = 0;
let saved = { hash: location.hash, source: "" };
async function save(): Promise<void> {
  clearTimeout(saving);
  const { source } = editor;
  // The address of a longer program stays as it was.
  if (source.length > MAX_SOURCE) return;
  const hash = source === STARTER_SOURCE ? "" : await toHash(source);
  if (source !== editor.source) return;
  if (hash !== location.hash) history.replaceState(null, "", hash || location.pathname + location.search);
  saved = { hash, source };
}

async function open(): Promise<string | null> {
  try {
    const source = await fromHash(location.hash);
    return source === null ? null : clean(source);
  } catch {
    tell("The program in this link is damaged or incomplete, so this is the example instead.");
    return null;
  }
}

const STARTER_SOURCE = clean(STARTER);
const linked = await open();
const editor = new Editor(find("editor"), linked ?? STARTER_SOURCE, {
  run: start,
  change() {
    resetButton.disabled = editor.source === STARTER_SOURCE;
    clearTimeout(saving);
    saving = window.setTimeout(() => void save(), 500);
    for (const line of document.querySelectorAll<HTMLElement>(".stale")) {
      line.hidden = run?.source === editor.source;
    }
  },
});
resetButton.disabled = editor.source === STARTER_SOURCE;
void save();

runButton.addEventListener("click", () => {
  if (run && run.end === null) {
    compiler.stop();
    return;
  }
  start();
  // On a small screen the result is below the code.
  if (matchMedia("(max-width: 820px)").matches) find("output").scrollIntoView();
});

resetButton.addEventListener("click", () => {
  const before = editor.source;
  editor.source = STARTER_SOURCE;
  start();
  tell("The example is back.", {
    name: "Undo",
    run() {
      editor.source = before;
      start();
    },
  });
});

shareButton.addEventListener("click", async () => {
  if (editor.source.length > MAX_SOURCE) {
    tell("This program is too long for a link.");
    return;
  }
  // Safari only allows copying at once, so wait only if the address is behind.
  if (saved.source !== editor.source) await save();
  await copy(location.href, shareButton, "Copy link", "The link is in the address bar.");
});

// Someone opened another link in this tab.
addEventListener("hashchange", async () => {
  if (location.hash === saved.hash) return;
  const source = await open();
  editor.source = source ?? STARTER_SOURCE;
  start();
});

const tabs = [find("tab-result"), find("tab-qasm")];
function choose(tab: HTMLElement): void {
  for (const other of tabs) {
    const chosen = other === tab;
    other.setAttribute("aria-selected", String(chosen));
    other.tabIndex = chosen ? 0 : -1;
    find(other.getAttribute("aria-controls")!).hidden = !chosen;
  }
}
for (const [i, tab] of tabs.entries()) {
  tab.addEventListener("click", () => choose(tab));
  tab.addEventListener("keydown", (event) => {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    const next = tabs[1 - i]!;
    choose(next);
    next.focus();
  });
}

start();
