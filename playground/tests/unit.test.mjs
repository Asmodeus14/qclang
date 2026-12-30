// The parts that need no page: numbers, links, lessons and the words of the language.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runnerImport } from "vite";

const load = async (name) => {
  const file = fileURLToPath(new URL(`../src/${name}`, import.meta.url));
  return (await runnerImport(file, { configFile: false, logLevel: "error" })).module;
};
const [numbers, link, language, lessons] = await Promise.all(
  ["numbers.ts", "link.ts", "language.ts", "lessons.ts"].map(load),
);

test("percentages are exact or say that they are not", () => {
  const { percent } = numbers;
  assert.equal(percent(0.5000000000000001), "50%");
  assert.equal(percent(0.9999999999999998), "100%");
  assert.equal(percent(1 / 16), "6.25%");
  assert.equal(percent(1 / 1024), "≈ 0.10%");
  assert.equal(percent(1 / 3), "≈ 33.33%");
  assert.equal(percent(0.00001), "0.001%");
  assert.equal(percent(1 / 2 ** 20), "< 0.01%");
  assert.equal(percent(1 - 1 / 2 ** 20), "> 99.99%");
});

test("amplitudes are written as in a book", () => {
  const { amplitude } = numbers;
  const r = Math.SQRT1_2;
  const cases = [
    [1, 0, "1"],
    [-1, 0, "−1"],
    [0, 1, "i"],
    [0, -1, "−i"],
    [0, 0, "0"],
    [r, 1e-17, "1/√2"],
    [-r, 0, "−1/√2"],
    [0, -r, "−i/√2"],
    [0.5, 0.5, "(1 + i)/2"],
    [-0.5, -0.5, "(−1 − i)/2"],
    [r, 0.5, "1/√2 + i/2"],
    [r / 2, 0, "1/(2√2)"],
    [(3 * r) / 2, 0, "3/(2√2)"],
    [0.75, 0, "3/4"],
    [Math.sqrt(3) / 2, 0, "√3/2"],
    [0.5, Math.sqrt(3) / 2, "(1 + i√3)/2"],
    [Math.cos(Math.PI / 8), 0, "≈ 0.9239"],
    [0, -Math.sin(Math.PI / 8), "≈ −0.3827i"],
    [0.8535533905932737, -0.35355339059327373, "≈ 0.8536 − 0.3536i"],
  ];
  for (const [re, im, text] of cases) assert.equal(amplitude(re, im), text, `${re} ${im}`);
});

test("an amplitude in exact form has that value", () => {
  // Read the text back, for every product of the gates' numbers.
  const value = (text) => {
    const js = text
      .replaceAll("−", "-")
      .replace(/√(\d+)/g, "Math.sqrt($1)")
      .replace(/(\d)Math/g, "$1*Math")
      .replace(/(\d)i/g, "$1*i")
      .replaceAll("iMath", "I*Math")
      .replace(/\bi\b/g, "I");
    return (I) => Function("I", `return ${js}`)(I);
  };
  const parts = [0];
  for (let n = 1; n <= 64; n++) for (let m = 0; m <= 8; m++) parts.push(Math.sqrt(n / 2 ** m));
  let exact = 0;
  for (const re of parts) {
    for (const im of [0, 0.5, -Math.SQRT1_2, re]) {
      if (re * re + im * im > 1 || (re === 0 && im === 0)) continue;
      const text = numbers.amplitude(re, im);
      assert.ok(!text.startsWith("≈"), text);
      const [at0, at1] = [value(text)(0), value(text)(1)];
      assert.ok(Math.abs(at0 - re) < 1e-9 && Math.abs(at1 - at0 - im) < 1e-9, `${re} ${im} ${text}`);
      exact++;
    }
  }
  assert.ok(exact > 500);
});

test("phases go from 0 up to 360 degrees", () => {
  const { phase } = numbers;
  const cases = [[1, 0, 0], [1, -1e-17, 0], [0, 1, 90], [-1, 0, 180], [-1, -1e-17, 180], [0, -1, 270], [1, 1, 45], [1, -1, 315]];
  for (const [re, im, degrees] of cases) assert.equal(phase(re, im) % 360, degrees % 360, `${re} ${im}`);
});

test("a link holds the lesson and the program, and nothing else is accepted", async () => {
  const { fromHash, MAX_SOURCE } = link;
  const toHash = (source) => link.toHash({ lesson: null, source });
  for (const source of ["", "a", "fn main() -> int {\n\treturn 0;\n}\n", "// Grüße, 量子, 🐈 |01>\n".repeat(300)]) {
    const hash = await toHash(source);
    assert.match(hash, /^#code=[\w-]*$/);
    assert.deepEqual(await fromHash(hash), { lesson: null, source });
    const both = await link.toHash({ lesson: "one-qubit", source });
    assert.equal(both, hash.replace("#", "#lesson=one-qubit&"));
    assert.deepEqual(await fromHash(both), { lesson: "one-qubit", source });
  }
  assert.equal(await toHash(null), "");
  assert.equal(await link.toHash({ lesson: "grover", source: null }), "#lesson=grover");
  assert.deepEqual(await fromHash("#lesson=grover"), { lesson: "grover", source: null });
  for (const none of ["", "#result"]) assert.deepEqual(await fromHash(none), { lesson: null, source: null });
  const good = await toHash("fn main() -> int { return 0; }");
  for (const bad of ["#code=", "#code=%%%", "#code=AAAA", good.slice(0, -6), await toHash("x".repeat(MAX_SOURCE + 1))]) {
    await assert.rejects(fromHash(bad), undefined, bad.slice(0, 40));
  }
  // A short link that unpacks to a huge text must not fill the memory.
  await assert.rejects(fromHash(await toHash("x".repeat(20_000_000))));
});

test("the highlighter knows the words of the compiler", () => {
  const lexer = readFileSync(new URL("../../compiler/src/lexer.rs", import.meta.url), "utf8");
  const words = [...lexer.matchAll(/#\[token\("([a-z]+)"\)\]/g)].map((match) => match[1]);
  assert.ok(words.length > 20);
  assert.deepEqual([...language.KEYWORDS].sort(), words.sort());
  const gates = lexer.match(/fn is_gate_name[^}]*?matches!\(([^}]*)\)/s)[1].matchAll(/"([a-z]+)"/g);
  assert.deepEqual([...language.GATES].sort(), [...gates].map((match) => match[1]).sort());
});

test("`||` is an operator and not the start of a state", () => {
  const blue = (code) =>
    language
      .highlight(code)
      .flat()
      .filter(({ colour }) => colour === "quantum")
      .map(({ text }) => text);
  assert.deepEqual(blue("fn f() { let v: bool = a ||0>b; U(1, 2, 3, q); let U: int = 1; }"), ["U"]);
  assert.deepEqual(blue("fn f() { qreg q[2] = |00>; u(1, 2, 3, q); }"), ["|00>", "u"]);
});

test("inout is a word only in front of a parameter", () => {
  const keywords = (code) =>
    language
      .highlight(code)
      .flat()
      .filter(({ text, colour }) => colour === "keyword" && text === "inout").length;
  assert.equal(keywords("fn f(inout q: qubit, inout r: qreg[2]) { H(q); }"), 2);
  assert.equal(keywords("fn f(inout inout: qubit) { X(inout); }"), 1);
  assert.equal(keywords("fn f(inout: qubit) { X(inout); }\nfn g() { qubit inout = |0>; }"), 0);
});

test("the words of modules are words only where they stand for one", () => {
  const keywords = (code) =>
    language
      .highlight(code)
      .flat()
      .filter(({ colour }) => colour === "keyword")
      .map(({ text }) => text);
  const code = 'import std::states;\nimport "lib/adders.qc" as wide;\npub fn f() {}';
  assert.deepEqual(keywords(code), ["import", "import", "as", "pub", "fn"]);
  assert.deepEqual(keywords("fn import(pub: int) { let as: int = import(pub); }"), ["fn", "int", "let", "int"]);
  assert.deepEqual(keywords("fn f() { import = 1; pub = as; }"), ["fn"]);
});

test("there are five lessons in order, each with its own programs", () => {
  const { LESSONS, promisesOf } = lessons;
  const titles = ["One qubit", "Entanglement", "Teleportation", "Deutsch-Jozsa", "Grover"];
  assert.deepEqual(LESSONS.map(({ title }) => title), titles);
  const folder = new URL("../src/lessons/", import.meta.url);
  assert.deepEqual(LESSONS.map(({ id }) => id).sort(), readdirSync(folder).sort());
  for (const lesson of LESSONS) {
    for (const file of ["start", "solution"]) {
      const text = readFileSync(new URL(`${lesson.id}/${file}.qc`, folder), "utf8").replaceAll("\r\n", "\n");
      assert.equal(lesson[file], text, `${lesson.id}/${file}.qc`);
    }
    assert.ok(promisesOf(lesson.start).length >= 3, lesson.id);
    assert.equal(`${lesson.text}${lesson.task}`.split("`").length % 2, 1, `${lesson.id}: a backtick is missing`);
  }
});

test("a lesson is complete only with all of its promises", () => {
  const { LESSONS, promisesOf, solves } = lessons;
  const lesson = LESSONS[0];
  const texts = promisesOf(lesson.start);
  assert.equal(texts.length, 4);
  const check = (texts, status = "kept", ok = true) => ({ ok, promises: texts.map((text) => ({ text, status })) });
  assert.equal(solves(lesson, check(texts)), true);
  assert.equal(solves(lesson, check(texts.toReversed())), true, "in any order");
  assert.equal(solves(lesson, check(["given 0 expect 0: 100%", ...texts])), true, "more promises");
  assert.equal(solves(lesson, check(texts.map((text) => text.replace(" expect", "\n        expect")))), true, "other spaces");
  assert.equal(solves(lesson, check([])), false);
  assert.equal(solves(lesson, check(texts.slice(1))), false);
  assert.equal(solves(lesson, check([...texts.slice(1), texts[1]])), false, "one promise twice");
  assert.equal(solves(lesson, check(texts, "kept", false)), false, "another error");
  for (const status of ["broken", "skipped", "invalid", "unchecked"]) {
    assert.equal(solves(lesson, check(texts, status)), false, status);
  }
});

test("a solution shows which lines are new", () => {
  const { LESSONS, newLines } = lessons;
  const marked = (before, after) => after.split("\n").filter((_, i) => newLines(before, after)[i]).join("|");
  assert.equal(marked("a\nb\nc", "a\nx\nb\nc\ny"), "x|y");
  assert.equal(marked("a\nb", "a\nb"), "");
  assert.equal(marked("", "a"), "a");
  assert.equal(marked("a\na", "a\na\na"), "a");
  const expected = [
    "X(q);|H(q);|Z(q);",
    "CNOT(a, b);|H(a);|CNOT(a, b);|X(b);",
    "if (m2 == 1) {|X(bob);|}|if (m1 == 1) {|Z(bob);|}",
    "H(out);|H(asked.0);|H(asked.1);",
    "H(b);|H(b);|X(a);|X(b);|X(m.0);|X(m.1);",
  ];
  const added = LESSONS.map(({ start, solution }) => marked(start, solution).replace(/ {2,}/g, ""));
  assert.deepEqual(added, expected);
});
