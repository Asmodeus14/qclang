// Colours for QCLang. Like the compiler's own `highlight.rs`: reserved words, gates and comments
// stand out, everything else is plain. Gates and qubit states share the blue of the results.
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import type { StreamParser } from "@codemirror/language";
import { Tag, highlightCode, tags } from "@lezer/highlight";

/** Every word of `lexer.rs`. A test compares the two lists. */
export const KEYWORDS = new Set(
  (
    "int float bool string qubit qreg cbit if else while for break continue return fn let mut in " +
    "qif qelse qfor range type struct tuple true false"
  ).split(" "),
);
export const GATES = new Set(
  "h x y z s sdg t tdg sx p rx ry rz u cnot cy cz ch cp crx cry crz swap ccx cswap".split(" "),
);

interface State {
  comment: boolean;
  /** Between `given` or `expect` and the `{` of the function. */
  promise: boolean;
  /** Between `import` and its `;`. */
  import: boolean;
  depth: number;
}

const quantum = Tag.define();

const parser: StreamParser<State> = {
  name: "qclang",
  startState: () => ({ comment: false, promise: false, import: false, depth: 0 }),
  copyState: (state) => ({ ...state }),
  token(stream, state) {
    if (state.comment || stream.match("/*")) {
      state.comment = !stream.match(/^.*?\*\//);
      if (state.comment) stream.skipToEnd();
      return "comment";
    }
    if (stream.match("//")) {
      stream.skipToEnd();
      return "comment";
    }
    if (stream.eatSpace() || stream.match(/^"[^"]*"?/) || stream.match(/^\d+(\.\d*)?/)) return null;
    // In `a ||0>b`, this is not the state `|0>`.
    if (stream.match("||")) return null;
    if (stream.match(/^\|[01]+>/)) return "quantum";
    const word = stream.match(/^[A-Za-z_]\w*/) as RegExpMatchArray | null;
    if (!word) {
      const c = stream.next();
      if (c === "{") {
        state.promise = false;
        state.depth++;
      }
      if (c === "}") state.depth = Math.max(0, state.depth - 1);
      if (c === ";") state.import = false;
      return null;
    }
    const name = word[0];
    if (KEYWORDS.has(name)) return "keyword";
    // Only words of the language where a promise can stand: `given` can also be a variable.
    if ((name === "given" || name === "expect") && state.depth === 0 && stream.match(/^\s+[^\s:]/, false)) {
      state.promise = true;
      return "keyword";
    }
    if (state.promise && /^(any|same|as|input)$/.test(name)) return "keyword";
    // The words of modules can be names too.
    if (state.depth === 0) {
      if (name === "import" && stream.match(/^\s+["A-Za-z_]/, false)) {
        state.import = true;
        return "keyword";
      }
      if (name === "pub" && stream.match(/^\s+fn\b/, false)) return "keyword";
      if (name === "as" && state.import) return "keyword";
    }
    // Only in front of a parameter: `inout` can also be a name.
    if (name === "inout" && state.depth === 0 && stream.match(/^\s+[A-Za-z_]/, false)) return "keyword";
    const applied = stream.match(/^\s*\(/, false);
    return applied && (GATES.has(name.toLowerCase()) || name === "measure") ? "quantum" : null;
  },
  indent(state, after, { unit }) {
    if (after.startsWith("{") && state.depth === 0) return 0;
    if (state.promise || (state.depth === 0 && after === "")) return null;
    return unit * Math.max(0, state.depth - (after.startsWith("}") ? 1 : 0));
  },
  languageData: { commentTokens: { line: "//" }, indentOnInput: /^\s*[{}]$/ },
  tokenTable: { quantum },
};

const language = StreamLanguage.define(parser);
const colours = HighlightStyle.define([
  { tag: tags.keyword, class: "keyword" },
  { tag: tags.comment, class: "comment" },
  { tag: quantum, class: "quantum" },
]);

/** For the editor. */
export const qclang = [language, syntaxHighlighting(colours)];

/** The lines of a program, each as pieces of text with the class of their colour. */
export function highlight(source: string): { text: string; colour: string }[][] {
  const lines: { text: string; colour: string }[][] = [[]];
  highlightCode(
    source,
    language.parser.parse(source),
    colours,
    (text, colour) => lines.at(-1)!.push({ text, colour }),
    () => lines.push([]),
  );
  return lines;
}
