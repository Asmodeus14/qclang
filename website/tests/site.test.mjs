import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createHighlighter } from "shiki";
import themes from "../src/code-themes.mjs";
import results from "../src/search-results.mjs";
import { convert, resolve, slug } from "../scripts/sync-docs.mjs";

const read = (path) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const grammar = JSON.parse(read("website/src/grammars/qc.json"));

test("links become addresses of the site or of the repository", () => {
  const from = "docs/language/syntax.md";
  assert.equal(slug("docs/development/NEXT_STEPS.md"), "development/next-steps");
  assert.equal(resolve("promises.md#a", from), "/qclang/docs/language/promises/#a");
  assert.equal(resolve("../README.md", from), "/qclang/docs/");
  assert.equal(resolve("../../README.md", from), "https://github.com/Asmodeus14/qclang/blob/master/README.md");
  assert.equal(resolve("assets", "docs/README.md"), "https://github.com/Asmodeus14/qclang/tree/master/docs/assets");
  assert.equal(resolve("https://openqasm.com/", from), "https://openqasm.com/");
  assert.throws(() => resolve("missing.md", from), /no such file/);
});

test("a page gets a title, a description and its own address on GitHub", () => {
  const source = "# The `qc` page\n\nSee [syntax](language/syntax.md). It is `[a](b.md)`.\n\n```rust\n[a](b.md)\n```\n";
  assert.equal(
    convert(source, "docs/page.md"),
    '---\ntitle: "The qc page"\ndescription: "See syntax. It is a."\n' +
      'editUrl: "https://github.com/Asmodeus14/qclang/edit/master/docs/page.md"\n' +
      'head: [{"tag":"title","content":"QCLang — The qc page"}]\n---\n\n' +
      "See [syntax](/qclang/docs/language/syntax/). It is `[a](b.md)`.\n\n```qc\n[a](b.md)\n```\n",
  );
  const description = (text) => convert(`# T\n\n${text}\n`, "docs/page.md").match(/^description: "(.*)"$/m)[1];
  assert.equal(description("Tests live here. Run them with:\n\n```bash\na\n```"), "Tests live here.");
  assert.equal(description("> **Old.** Not\n> updated.\n\nText."), "Old. Not updated.");
  const own = convert("---\ntitle: Mine\n---\n# Other\n\nText.\n", "docs/page.md");
  assert.match(own, /^---\ntitle: Mine\ndescription: "Text\."\neditUrl: /);
  assert.throws(() => convert("Text\n", "docs/page.md"), /no "# Title"/);
});

test("search engines get a title and a description that fit", () => {
  const page = convert("# Promises\n\nText.\n", "docs/language/promises.md");
  const [title, description] = results["language/promises"];
  assert.ok(page.startsWith(`---\ntitle: "Promises"\ndescription: ${JSON.stringify(description)}\n`));
  assert.ok(page.includes(`\nhead: ${JSON.stringify([{ tag: "title", content: title }])}\n---\n`));
  for (const [slug, [title, description]] of Object.entries(results)) {
    assert.match(title, /^QCLang .{1,53}$/, slug);
    assert.ok(description.length >= 140 && description.length <= 155, `${slug}: ${description.length} characters`);
  }
  for (const i of [0, 1]) assert.equal(new Set(Object.values(results).map((result) => result[i])).size, Object.keys(results).length);
});

test("the grammar has every word and gate of the compiler", () => {
  const lexer = read("compiler/src/lexer.rs");
  const words = [...lexer.matchAll(/#\[token\("([a-z]+)"\)\]/g)].map((match) => match[1]);
  const names = lexer.match(/fn is_gate_name[^}]*?matches!\(([^}]*)\)/s)[1].matchAll(/"([a-z]+)"/g);
  const gates = [...names].map((match) => match[1]);
  assert.ok(words.length > 20 && gates.length > 20);
  const patterns = grammar.repository.code.patterns.map(({ match }) => match);
  const listed = (index) => patterns[index].match(/\(([^()]*)\)/)[1].replace("?i:", "").split("|");
  const reserved = grammar.repository.code.patterns.flatMap(({ name }, i) =>
    /keyword|storage|support\.type|constant\.language/.test(name) ? listed(i) : [],
  );
  assert.deepEqual(reserved.sort(), words.sort());
  const gate = grammar.repository.code.patterns.findIndex(({ name }) => name.includes("gate"));
  assert.deepEqual(listed(gate).sort(), gates.sort());
});

test("`||` is an operator and not the start of a state", async () => {
  const highlighter = await createHighlighter({ themes, langs: [grammar] });
  const scopes = (code) =>
    highlighter
      .codeToTokensBase(code, { lang: "qc", theme: "qclang-light", includeExplanation: true })
      .flat()
      .flatMap(({ explanation }) => explanation)
      .filter(({ scopes }) => scopes.some(({ scopeName }) => /ket|gate/.test(scopeName)))
      .map(({ content }) => content);
  assert.deepEqual(scopes("fn f() { let v: bool = a ||0>b; U(1, 2, 3, q); let U: int = 1; }"), ["U"]);
  assert.deepEqual(scopes("fn f() { qreg q[2] = |00>; u(1, 2, 3, q); }"), ["|00>", "u"]);
  highlighter.dispose();
});

test("inout is a word only in front of a parameter", async () => {
  const highlighter = await createHighlighter({ themes, langs: [grammar] });
  const BOLD = 2;
  const words = (code) =>
    highlighter
      .codeToTokensBase(code, { lang: "qc", theme: "qclang-light" })
      .flat()
      .filter(({ content, fontStyle }) => content.trim() === "inout" && fontStyle === BOLD).length;
  assert.equal(words("fn f(inout q: qubit, inout r: qreg[2]) { H(q); }"), 2);
  assert.equal(words("fn f(inout inout: qubit) { X(inout); }"), 1);
  assert.equal(words("fn f(inout: qubit) { X(inout); }"), 0);
  highlighter.dispose();
});

test("the words of modules are words only where they stand for one", async () => {
  const highlighter = await createHighlighter({ themes, langs: [grammar] });
  const BOLD = 2;
  const words = (code) =>
    highlighter
      .codeToTokensBase(code, { lang: "qc", theme: "qclang-light" })
      .flat()
      .filter(({ content, fontStyle }) => /^(import|as|pub)$/.test(content.trim()) && fontStyle === BOLD)
      .map(({ content }) => content.trim());
  const code = 'import std::states;\nimport "lib/adders.qc" as wide;\nimport std::gates as more;\npub fn f() {}';
  assert.deepEqual(words(code), ["import", "import", "as", "import", "as", "pub"]);
  assert.deepEqual(words("fn import(pub: int) {\n    let as: int = import(pub);\n    import = 1;\n    pub = as;\n}"), []);
  highlighter.dispose();
});

test("promises are coloured, and variables with the same names are not", async () => {
  const highlighter = await createHighlighter({ themes, langs: [grammar] });
  const accent = themes[0].settings.find(({ scope }) => scope?.includes("keyword.other.promise")).settings.foreground;
  const coloured = (code) =>
    highlighter
      .codeToTokensBase(code, { lang: "qc", theme: "qclang-light" })
      .flat()
      .filter(({ color }) => color.toLowerCase() === accent)
      .map(({ content }) => content.trim());
  assert.deepEqual(coloured("fn f(q: qubit) -> qubit\n    given any expect exactly same as input\n{"), [
    "given", "any", "expect", "exactly", "same", "as", "input",
  ]);
  assert.deepEqual(coloured("{\n    let given: int = 1;\n    given = 2;\n    let same: int = given + any;\n}"), []);
  highlighter.dispose();
});
