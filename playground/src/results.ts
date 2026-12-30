import type {
  Branch,
  CheckResult,
  Diagnostic,
  Place,
  PromiseResult,
  SimulateResult,
} from "../../wasm/pkg/qclang_wasm.js";
import type { End } from "./compiler";
import { button, dial, h, icon } from "./dom";
import type { Status } from "./dom";
import type { Mark } from "./editor";
import { amplitude, percent, phase } from "./numbers";

/** What is known about one run. */
export interface Run {
  source: string;
  check: CheckResult | null;
  simulation: SimulateResult | null;
  /** Null while it is going on. */
  end: End | null;
}

export interface Actions {
  select(start: number, end: number): void;
  run(): void;
}

const ISSUES = "https://github.com/Asmodeus14/qclang/issues/new";

const count = (n: number, thing: string) => `${n.toLocaleString("en")} ${thing}${n === 1 ? "" : "s"}`;

/** The errors that belong to a promise are shown with it, all others on their own. */
function sort(check: CheckResult) {
  const promises = check.promises.map((promise) => ({ promise, notes: [] as Diagnostic[] }));
  const others: Diagnostic[] = [];
  for (const diagnostic of check.diagnostics) {
    const owner = promises.find(
      ({ promise }) => diagnostic.kind === "promise" && promise.start === diagnostic.start,
    );
    (owner ? owner.notes : others).push(diagnostic);
  }
  return { promises, others };
}

/** The answer to "did it work?", in one line. */
export function verdict(run: Run): { status: Status | null; text: string } {
  const { check, end } = run;
  if (end?.kind === "crashed") {
    return { status: "error", text: "The compiler crashed and has been restarted" };
  }
  if (end?.kind === "missing") return { status: "error", text: "The compiler could not be loaded" };
  if (!check) return { status: null, text: end ? "Stopped" : "Running" };
  const all = check.promises.length;
  const having = (status: string) => check.promises.filter((p) => p.status === status).length;
  const [broken, invalid, skipped] = [having("broken"), having("invalid"), having("skipped")];
  const errors = check.diagnostics.filter((d) => d.severity === "error").length;
  if (broken > 0) {
    return {
      status: "broken",
      text: all === 1 ? "The promise is broken" : `${broken} of ${all} promises broken`,
    };
  }
  if (invalid > 0) {
    return { status: "error", text: `${invalid} of ${count(all, "promise")} could not be checked` };
  }
  if (!check.ok) return { status: "error", text: `${count(errors, "error")} in the program` };
  if (all === 0) return { status: null, text: "Valid, with no promises to check" };
  if (skipped > 0) {
    return { status: "skipped", text: `${all - skipped} of ${count(all, "promise")} kept, ${skipped} skipped` };
  }
  return { status: "kept", text: all === 1 ? "The promise is kept" : `All ${all} promises kept` };
}

/** What to mark in the code. */
export function marks(check: CheckResult): Mark[] {
  const found: Mark[] = [];
  const add = (place: Place, status: Mark["status"], text: string) => {
    if (inProgram(place) && place.start !== null && place.end !== null) {
      found.push({ start: place.start, end: place.end, status, text });
    }
  };
  for (const promise of check.promises) add(promise, promise.status, `Promise ${promise.status}`);
  for (const diagnostic of check.diagnostics) {
    const { kind, severity, message } = diagnostic;
    if (kind !== "promise" || severity === "error") add(diagnostic, severity, message);
    for (const related of diagnostic.related) add(related, "related", related.label);
  }
  return found;
}

/** The lines of the code that an error is about, with its places marked, as in the terminal. */
function excerpt(diagnostic: Diagnostic, source: string): HTMLElement | null {
  const all = [{ ...diagnostic, label: "", main: true }];
  for (const related of diagnostic.related) all.push({ ...diagnostic, ...related, main: false });
  const places = all.filter(inProgram);
  const lines = new Map<number, typeof places>();
  for (const place of places) {
    if (place.line !== null) lines.set(place.line, [...(lines.get(place.line) ?? []), place]);
  }
  if (lines.size === 0) return null;
  const starts = [0];
  for (let i = source.indexOf("\n"); i >= 0; i = source.indexOf("\n", i + 1)) starts.push(i + 1);
  const rows = [...lines].sort(([a], [b]) => a - b).map(([number, marked]) => {
    const from = starts[number - 1] ?? source.length;
    const to = starts[number] === undefined ? source.length : starts[number] - 1;
    const code = h("code", {});
    let at = from;
    for (const place of marked.sort((a, b) => a.start! - b.start!)) {
      const start = Math.max(at, Math.min(place.start!, to));
      const end = Math.max(start, Math.min(place.end!, to));
      // An error at the end of a line has no character of its own to mark.
      const text = start === end ? "\u00a0" : source.slice(start, end);
      code.append(source.slice(at, start), h("mark", { class: place.main ? diagnostic.severity : "related" }, text));
      at = end;
    }
    code.append(source.slice(at, to));
    const labels = marked.filter((place) => place.label).map((place) => place.label);
    return h(
      "tr",
      {},
      h("th", { scope: "row" }, String(number)),
      h("td", {}, code, labels.length > 0 && h("span", { class: "label" }, labels.join(", "))),
    );
  });
  return h("div", { class: "excerpt" }, h("table", {}, h("tbody", {}, ...rows)));
}

/** The other files are in the library, which the editor does not show. */
function inProgram(place: Place): boolean {
  return place.file === "main.qc";
}

function where(place: Place, actions: Actions) {
  if (place.line === null) return null;
  if (!inProgram(place)) return h("span", {}, `${place.file}, line ${place.line}, column ${place.col}`);
  return button("place", `line ${place.line}, column ${place.col}`, () => actions.select(place.start!, place.end!));
}

function facts(diagnostic: Diagnostic): (HTMLElement | null)[] {
  const pairs = (["given", "expected", "actual", "when"] as const).filter((name) => diagnostic[name] !== null);
  const titles = { given: "Given", expected: "Expected", actual: "Actual", when: "When" };
  return [
    pairs.length > 0
      ? h("dl", {}, ...pairs.flatMap((name) => [h("dt", {}, titles[name]), h("dd", {}, diagnostic[name])]))
      : null,
    diagnostic.hint ? h("p", { class: "hint" }, `Hint: ${diagnostic.hint}`) : null,
  ];
}

function problem(diagnostic: Diagnostic, source: string, actions: Actions): HTMLElement {
  const { severity, kind, message } = diagnostic;
  return h(
    "article",
    { class: `problem ${severity}` },
    h("h2", {}, icon(severity), message),
    h("p", { class: "kind" }, h("code", {}, `${severity}[${kind}]`), " ", where(diagnostic, actions)),
    excerpt(diagnostic, source),
    ...facts(diagnostic),
  );
}

const REASONS: Partial<Record<PromiseResult["status"], string>> = {
  skipped: "This function is too large to simulate exactly.",
  invalid: "An error stopped this check. It is shown above.",
};

function promiseRow(promise: PromiseResult, notes: Diagnostic[], actions: Actions): HTMLElement {
  const code = button("promise-code", h("code", {}, promise.text), () =>
    actions.select(promise.start!, promise.end!),
  );
  code.title = `Show line ${promise.line}`;
  const details = notes.map((note) =>
    h(
      "div",
      { class: "note" },
      // The badge says it already.
      note.message !== `'${promise.function}' does not do what it promises` && h("p", {}, note.message),
      ...facts(note),
    ),
  );
  // The compiler gives no reason of its own here if the program also has errors.
  if (notes.length === 0 && promise.status in REASONS) {
    details.push(h("div", { class: "note" }, h("p", { class: "hint" }, REASONS[promise.status]!)));
  }
  return h(
    "li",
    { class: promise.status },
    h("span", { class: `badge ${promise.status}` }, icon(promise.status), promise.status),
    h("div", {}, h("span", { class: "of" }, promise.function), code, ...details),
  );
}

/** The first rows, and a button for the others. */
function limited(rows: HTMLElement[], first: number, name: string, total: number): HTMLElement[] {
  if (rows.length <= first) return rows;
  for (const row of rows.slice(first)) row.hidden = true;
  const columns = String([...rows[0]!.children].reduce((n, cell) => n + ((cell as HTMLTableCellElement).colSpan ?? 1), 0));
  const most = total > rows.length ? `Show the ${rows.length} most likely of ${total.toLocaleString("en")} ${name}` : `Show all ${rows.length} ${name}`;
  const more = button("more", most, () => {
    for (const row of rows) row.hidden = false;
    line.remove();
  });
  const line = h("tr", {}, h("td", { colspan: columns }, more));
  return [...rows, line];
}

function bar(probability: number): HTMLElement {
  const fill = h("span", {});
  fill.style.width = `${probability * 100}%`;
  return h("td", { class: "bar-cell" }, h("span", { class: "chart" }, fill));
}

const share = (probability: number) => h("td", { class: "share", title: String(probability) }, percent(probability));

const names = (branch: Branch) => branch.qubits.join(", ");

function head(...columns: [string, string][]): HTMLElement {
  return h(
    "thead",
    {},
    h("tr", {}, ...columns.map(([text, span]) => h("th", { scope: "col", colspan: span }, text))),
  );
}

function outcomes(result: SimulateResult & { ok: true }): HTMLElement {
  const rows = result.outcomes.map(({ bits, probability }) =>
    h("tr", {}, h("th", { scope: "row" }, bits), share(probability), bar(probability)),
  );
  return h(
    "section",
    { class: "outcomes" },
    h("h2", {}, "Measurement results"),
    result.bit_count > 1 &&
      h("p", { class: "note-line" }, "The digits are the bits in the order of the OpenQASM code, from left to right."),
    h(
      "table",
      {},
      head(["Result", "1"], ["Probability", "2"]),
      h("tbody", {}, ...limited(rows, 16, "results", result.outcome_count)),
    ),
  );
}

function states(result: SimulateResult & { ok: true }): HTMLElement | null {
  const left = result.branches.filter((branch) => branch.qubits.length > 0);
  if (left.length === 0) return null;
  const same = left.every((branch) => names(branch) === names(left[0]!));
  const measured = result.bit_count > 0;
  const repeated = new Set(left.map((branch) => branch.bits)).size < left.length;
  const groups = left.map((branch) => {
    const rows = branch.state.map(({ digits, re, im, probability }) =>
      h(
        "tr",
        {},
        h("th", { scope: "row" }, `|${digits}>`),
        share(probability),
        bar(probability),
        h("td", { class: "phase" }, dial(phase(re, im))),
        h("td", { class: "amplitude" }, amplitude(re, im)),
      ),
    );
    let title = `If the result is ${branch.bits}`;
    if (repeated) title += ` (${percent(branch.probability)})`;
    if (!same) title += `, for ${names(branch)}`;
    const top = h("tr", { class: "group" }, h("th", { scope: "rowgroup", colspan: "5" }, title));
    return h("tbody", {}, ...(measured ? [top] : []), ...limited(rows, 16, "amplitudes", branch.amplitude_count));
  });
  const first = 8;
  for (const group of groups.slice(first)) group.hidden = true;
  const more = button("more", "", () => {
    for (const group of groups) group.hidden = false;
    more.remove();
  });
  more.textContent =
    result.branch_count > result.branches.length
      ? `Show the states for the ${left.length} most likely of ${result.branch_count.toLocaleString("en")} results`
      : `Show the states for all ${left.length} results`;
  const qubits = left[0]!.qubits;
  const order = qubits.length > 1 ? `The digits are ${names(left[0]!)}, from left to right.` : `Qubit ${qubits[0]}`;
  return h(
    "section",
    { class: "states" },
    h("h2", {}, measured ? "State of the unmeasured qubits" : "State at the end"),
    same && h("p", { class: "note-line" }, order),
    h("table", {}, head(["State", "1"], ["Probability", "2"], ["Phase", "1"], ["Amplitude", "1"]), ...groups),
    groups.length > first && more,
  );
}

function output(run: Run, actions: Actions): (HTMLElement | null)[] {
  const { check, simulation, end } = run;
  if (!simulation) {
    return [end ? null : h("p", { class: "note-line" }, "Simulating the program")];
  }
  if (!simulation.ok) {
    const known = new Set(check?.diagnostics.map((diagnostic) => diagnostic.text));
    return simulation.diagnostics
      .filter((diagnostic) => !known.has(diagnostic.text))
      .map((diagnostic) => problem(diagnostic, run.source, actions));
  }
  const nothing = simulation.bit_count === 0 && simulation.branches.every((branch) => branch.qubits.length === 0);
  if (nothing) return [h("p", { class: "note-line" }, "The program uses no qubits, so there is no state to show.")];
  return [simulation.bit_count > 0 ? outcomes(simulation) : null, states(simulation)];
}

function failure(end: End, checked: boolean, actions: Actions): HTMLElement | null {
  if (end.kind === "stopped") {
    const what = checked ? "You stopped the simulation, so there is no state to show." : "You stopped this run.";
    return h("p", { class: "failure" }, `${what} Press Run to start it again.`);
  }
  if (end.kind === "missing") {
    return h(
      "div",
      { class: "failure" },
      h("p", {}, "Check your connection, then try again. Your program is still in the editor."),
      h("pre", {}, end.message),
      button("again", "Try again", actions.run),
    );
  }
  if (end.kind === "crashed") {
    const query = new URLSearchParams({
      title: "The compiler crashed in the playground",
      body: `Message:\n\n    ${end.message}\n\nThe program that caused it:\n\n`,
    });
    return h(
      "div",
      { class: "failure" },
      h("p", {}, "Your program is still in the editor, and you can run it again. A crash is always a mistake in the compiler, not in your program."),
      h("pre", {}, end.message),
      h("a", { href: `${ISSUES}?${query}`, target: "_blank", rel: "noreferrer" }, "Report this crash"),
    );
  }
  return null;
}

/** `news` stands right below the verdict. */
export function showResult(
  panel: HTMLElement,
  run: Run,
  stale: boolean,
  actions: Actions,
  news: HTMLElement | null,
): void {
  const { status, text } = verdict(run);
  const parts: (HTMLElement | null)[] = [
    h("p", { class: "verdict" }, status && icon(status), text),
    h("p", { class: "stale", ...(stale ? {} : { hidden: "" }) }, "The program has changed since this run."),
    news,
    run.end && failure(run.end, run.check !== null, actions),
  ];
  if (run.check) {
    const { promises, others } = sort(run.check);
    parts.push(...others.map((diagnostic) => problem(diagnostic, run.source, actions)));
    if (promises.length > 0) {
      const rows = promises.map(({ promise, notes }) => promiseRow(promise, notes, actions));
      parts.push(h("section", { class: "promises" }, h("h2", {}, "Promises"), h("ul", {}, ...rows)));
    }
    parts.push(...output(run, actions));
  }
  panel.replaceChildren(...parts.filter((part) => part !== null));
}

export function showQasm(panel: HTMLElement, run: Run, stale: boolean, copy: (text: string, from: HTMLButtonElement) => void): void {
  const qasm = run.check?.qasm;
  if (!qasm) {
    const why = run.check
      ? "There is no circuit yet. The compiler only writes one when the program has no errors and no promise is broken."
      : "There is no circuit yet.";
    panel.replaceChildren(h("p", { class: "note-line" }, why));
    return;
  }
  const from = button("copy", "Copy", () => copy(qasm, from));
  panel.replaceChildren(
    from,
    h("p", { class: "stale", ...(stale ? {} : { hidden: "" }) }, "The program has changed since this run."),
    h("pre", { class: "qasm" }, qasm),
  );
}
