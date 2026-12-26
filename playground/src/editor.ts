import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, indentOnInput, indentUnit } from "@codemirror/language";
import { ChangeSet, EditorState, Prec, RangeSet, StateEffect, StateField } from "@codemirror/state";
import type { Extension, Range } from "@codemirror/state";
import {
  Decoration,
  EditorView,
  GutterMarker,
  drawSelection,
  gutter,
  highlightActiveLine,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import type { DecorationSet } from "@codemirror/view";
import { icon } from "./dom";
import type { Status } from "./dom";
import { qclang } from "./language";

/** Something to show in the code: a promise in the margin, an error or a place that belongs to it. */
export interface Mark {
  start: number;
  end: number;
  status: Status | "related";
  text: string;
}

class Sign extends GutterMarker {
  constructor(
    readonly status: Status,
    readonly text: string,
  ) {
    super();
  }
  override eq(other: Sign) {
    return other.status === this.status && other.text === this.text;
  }
  override toDOM() {
    const sign = document.createElement("span");
    sign.title = this.text;
    sign.append(icon(this.status));
    return sign;
  }
}

interface Marks {
  signs: RangeSet<Sign>;
  code: DecorationSet;
}

const setMarks = StateEffect.define<Mark[]>();

/** The most serious one wins if a line has several. */
const ORDER: Status[] = ["broken", "error", "invalid", "warning", "skipped", "kept"];

function draw(marks: Mark[], state: EditorState): Marks {
  const signs = new Map<number, Mark & { status: Status }>();
  const code: Range<Decoration>[] = [];
  const lines = new Set<number>();
  const size = state.doc.length;
  for (const mark of marks) {
    const start = Math.min(mark.start, size);
    const line = state.doc.lineAt(start);
    const { status } = mark;
    if (status !== "related") {
      const other = signs.get(line.from);
      if (!other || ORDER.indexOf(status) < ORDER.indexOf(other.status)) {
        signs.set(line.from, { ...mark, status });
      }
    }
    if (status === "kept" || status === "skipped") continue;
    if (status !== "related" && status !== "warning" && !lines.has(line.from)) {
      lines.add(line.from);
      code.push(Decoration.line({ class: "bad-line" }).range(line.from));
    }
    // Show an error at the end of a line on the last character.
    const end = Math.min(Math.max(mark.end, start + 1), size);
    const from = end > start && start < line.to ? start : Math.max(line.from, start - 1);
    if (end > from) {
      code.push(
        Decoration.mark({ class: `at-${status}`, attributes: { title: mark.text } }).range(from, end),
      );
    }
  }
  const sorted = [...signs].sort(([a], [b]) => a - b);
  return {
    signs: RangeSet.of(sorted.map(([at, mark]) => new Sign(mark.status, mark.text).range(at))),
    code: Decoration.set(code, true),
  };
}

const marksField = StateField.define<Marks>({
  create: () => ({ signs: RangeSet.empty, code: Decoration.none }),
  update(marks, transaction) {
    for (const effect of transaction.effects) {
      if (effect.is(setMarks)) return draw(effect.value, transaction.state);
    }
    if (!transaction.docChanged) return marks;
    return {
      signs: marks.signs.map(transaction.changes),
      code: marks.code.map(transaction.changes),
    };
  },
  provide: (field) => EditorView.decorations.from(field, (marks) => marks.code),
});

export interface Events {
  run(): void;
  change(): void;
}

export class Editor {
  readonly #view: EditorView;
  readonly #extensions: Extension[];
  /** The other programs, each with its own history for undo. */
  readonly #others = new Map<string, EditorState>();
  #place: string;
  /** What was typed since the run that the marks belong to, to find their places again. */
  #typed: ChangeSet;
  /** The same for the run that is going on. */
  #typing: ChangeSet;

  constructor(parent: HTMLElement, place: string, source: string, events: Events) {
    const run = () => {
      events.run();
      return true;
    };
    this.#extensions = [
      gutter({
        class: "signs",
        markers: (view) => view.state.field(marksField).signs,
        initialSpacer: () => new Sign("kept", ""),
      }),
      lineNumbers(),
      history(),
      drawSelection(),
      indentOnInput(),
      indentUnit.of("    "),
      bracketMatching(),
      highlightActiveLine(),
      qclang,
      marksField,
      Prec.highest(keymap.of([{ key: "Mod-Enter", run }])),
      keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
      EditorView.contentAttributes.of({
        "aria-label": "QCLang program. Press Escape, then Tab, to leave the editor.",
        spellcheck: "false",
        autocapitalize: "off",
        autocorrect: "off",
      }),
      EditorView.updateListener.of((update) => {
        if (!update.docChanged) return;
        this.#typed = this.#typed.compose(update.changes);
        this.#typing = this.#typing.compose(update.changes);
        events.change();
      }),
    ];
    this.#place = place;
    const state = this.#new(source);
    this.#typed = this.#typing = ChangeSet.empty(state.doc.length);
    this.#view = new EditorView({ parent, state });
  }

  #new(source: string): EditorState {
    return EditorState.create({ doc: source, extensions: this.#extensions });
  }

  /** Go to the program of another place. Undo never leads from one place to another. */
  open(place: string, source: string): void {
    this.#others.set(this.#place, this.#view.state);
    const before = this.#others.get(place);
    const state = before?.doc.toString() === source ? before : this.#new(source);
    this.#place = place;
    this.#typed = this.#typing = ChangeSet.empty(state.doc.length);
    this.#view.setState(state);
    this.#view.dispatch({ effects: EditorView.scrollIntoView(0) });
  }

  get source(): string {
    return this.#view.state.doc.toString();
  }

  /** One step that can be undone. */
  set source(text: string) {
    const { state } = this.#view;
    this.#view.dispatch({
      changes: { from: 0, to: state.doc.length, insert: text },
      selection: { anchor: 0 },
      scrollIntoView: true,
    });
  }

  /** The program for a run. The next marks belong to it, even if it changes in the meantime. */
  begin(): string {
    this.#typing = ChangeSet.empty(this.#view.state.doc.length);
    return this.source;
  }

  mark(marks: Mark[]): void {
    this.#typed = this.#typing;
    const moved = marks.map((mark) => ({ ...mark, start: this.#now(mark.start), end: this.#now(mark.end) }));
    this.#view.dispatch({ effects: setMarks.of(moved) });
  }

  #now(place: number): number {
    return this.#typed.mapPos(Math.min(place, this.#typed.length));
  }

  /** Select a place of the marked program, wherever it is now. */
  select(start: number, end: number): void {
    const [anchor, head] = [this.#now(start), this.#now(end)];
    this.#view.dispatch({
      selection: { anchor, head },
      effects: EditorView.scrollIntoView(anchor, { y: "center" }),
    });
    this.#view.focus();
  }

  focus(): void {
    this.#view.focus();
  }
}
