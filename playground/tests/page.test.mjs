// The built page in a real browser: npm run build, then npm test.
//
// Uses the installed Chrome. BROWSER=msedge takes Edge instead, and BROWSER=firefox or webkit the
// one that `npx playwright-core install` has downloaded.
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import test, { after, before } from "node:test";
import * as playwright from "playwright-core";
import { deflateRawSync } from "node:zlib";
import * as compiler from "../../wasm/pkg/qclang_wasm.js";
import { serve } from "./serve.mjs";

const ROOT = new URL("../../", import.meta.url);
const read = (name) => readFileSync(new URL(name, ROOT), "utf8").replaceAll("\r\n", "\n");
const STARTER = read("playground/src/starter.qc");
const BROKEN = STARTER.replace("given 10 expect |00> - |11>", "given 00 expect |00> - |11>");
const main = (body) => `fn main() -> int {\n${body}\n    return 0;\n}\n`;
const LONG = main(
  `    qreg q[20] = |${"0".repeat(20)}>;\n    for i in range(0, 50) {\n        H(q);\n    }`,
);

const ZEROS = "0".repeat(21);
const STATUSES = `fn one(q: qubit) -> qubit
    given 0 expect 0: 100%
{
    return q;
}

fn two(q: qubit) -> qubit
    given 0 expect 1: 100%
{
    return q;
}

fn three() -> qreg[21]
    expect ${ZEROS}: 100%
{
    qreg q[21] = |${ZEROS}>;
    return q;
}

fn four(n: int, q: qubit) -> qubit
    given 0, n = 0 expect 0: 100%
{
    RX(1 / n, q);
    return q;
}

${main("    qubit q = |0>;\n    H(q);")}`;

const name = process.env.BROWSER ?? "chrome";
const chromium = !["firefox", "webkit"].includes(name);
let browser;
let server;

before(async () => {
  assert.ok(existsSync(new URL("playground/dist/index.html", ROOT)), "build the page first: npm run build");
  server = await serve(new URL("playground/dist/", ROOT), "/qclang/playground/");
  browser = await (chromium ? playwright.chromium.launch({ channel: name }) : playwright[name].launch());
});
after(async () => {
  await browser?.close();
  server?.stop();
});

const link = (source) =>
  `${server.page}#code=${deflateRawSync(Buffer.from(source)).toString("base64url")}`;

/** Firefox logs the first on any page that uses its CompressionStream, even an empty one, and the
 * second when CodeMirror moves its line numbers while the code scrolls. */
const FIREFOX = /execution of microtasks on this page was reordered|scroll-linked positioning effect/;

/** Runs `body` with a page on which any error or any contact with another site fails the test. */
async function visit(address, body, { expected = [], ...options } = {}) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, ...options });
  context.setDefaultTimeout(20_000);
  const page = await context.newPage();
  const wrong = [];
  page.on("pageerror", (error) => wrong.push(`error: ${error.message}`));
  page.on("console", (message) => {
    if (["error", "warning"].includes(message.type())) wrong.push(`console: ${message.text()}`);
  });
  page.on("request", (request) => {
    if (!request.url().startsWith(server.page)) wrong.push(`request: ${request.url()}`);
  });
  page.on("response", (response) => {
    if (response.status() !== 200) wrong.push(`${response.status()}: ${response.url()}`);
  });
  try {
    await page.goto(address);
    await body(page);
    const surprises = wrong.filter((text) => ![FIREFOX, ...expected].some((pattern) => pattern.test(text)));
    assert.deepEqual(surprises, []);
  } finally {
    await context.close();
  }
}

const ended = (page) => page.waitForFunction(() => document.querySelector("#heard").textContent !== "");
const verdict = (page) => page.textContent(".verdict");
const texts = (page, selector) => page.locator(selector).allTextContents();
// The editor only has the lines that are in view, so this is for short programs. It finds out which
// ones those are in the frame after a change.
const program = (page) =>
  page.evaluate(async () => {
    for (let i = 0; i < 2; i++) await new Promise(requestAnimationFrame);
    return [...document.querySelectorAll(".cm-line")].map((line) => line.textContent).join("\n");
  });
async function type(page, text) {
  await page.click(".cm-content");
  await page.keyboard.press("ControlOrMeta+a");
  // Pasting, unlike typing, adds no indentation.
  await page.keyboard.insertText(text);
}
const waitFor = (page, text) =>
  page.waitForFunction((text) => document.querySelector(".verdict")?.textContent === text, text);

// The limit is for all tests of a group together, on a slow computer.
const all = { concurrency: 4, timeout: 240_000 };

test("the playground", all, async (t) => {
  const it = (title, body) => t.test(title, body);
  const tests = [
    it("shows the example, its promises and its exact state at once", () =>
      visit(server.page, async (page) => {
        await ended(page);
        assert.equal(await verdict(page), "All 3 promises kept");
        assert.deepEqual(await texts(page, ".badge"), ["kept", "kept", "kept"]);
        assert.equal(await page.locator(".signs .icon.kept").count(), 4, "three and the hidden spacer");
        assert.deepEqual(await texts(page, ".states tbody th"), ["|00>", "|11>"]);
        assert.deepEqual(await texts(page, ".states .share"), ["50%", "50%"]);
        assert.deepEqual(await texts(page, ".states .amplitude"), ["1/√2", "1/√2"]);
        assert.deepEqual(await texts(page, ".dial title"), ["Phase 0°", "Phase 0°"]);
        assert.equal(await page.isDisabled("#reset"), true);
        assert.equal(new URL(page.url()).hash, "");
        await page.click("#tab-qasm");
        assert.equal(await page.isVisible("#result"), false);
        assert.match(await page.textContent(".qasm"), /OPENQASM 3\.0;[^]*qubit\[1\] a;[^]*h a\[0\];\ncx a\[0\], b\[0\];/);
      })),

    it("shows what the program does even if a promise is broken", () =>
      visit(link(BROKEN), async (page) => {
        await ended(page);
        assert.equal(await verdict(page), "1 of 3 promises broken");
        assert.deepEqual(await texts(page, ".badge"), ["kept", "kept", "broken"]);
        assert.deepEqual(await texts(page, ".promises dt"), ["Given", "Expected", "Actual"]);
        assert.deepEqual(await texts(page, ".promises dd"), ["00", "|00> - |11>", "|00> + |11>"]);
        assert.match(await page.textContent(".promises .hint"), /not the phases/);
        assert.equal(await page.textContent(".at-broken"), "given 00 expect |00> - |11>");
        assert.equal(await page.locator(".signs .icon.broken").count(), 1);
        assert.deepEqual(await texts(page, ".states .share"), ["50%", "50%"]);
        await page.click("#tab-qasm");
        assert.match(await page.textContent("#qasm"), /no promise is broken/);
      })),

    it("shows every status of a promise", () =>
      visit(link(STATUSES), async (page) => {
        await ended(page);
        assert.equal(await verdict(page), "1 of 4 promises broken");
        assert.deepEqual(await texts(page, ".badge"), ["kept", "broken", "skipped", "invalid"]);
        assert.deepEqual(await texts(page, ".promises .of"), ["one", "two", "three", "four"]);
        assert.match(await page.textContent(".promises li.skipped .note"), /too large/);
        assert.match(await page.textContent(".problem"), /[Dd]ivi/, "why the last one is invalid");
        assert.equal(await page.locator(".cm-editor .signs .icon.invalid, .cm-editor .signs .icon.skipped").count(), 2);
      })),

    it("points to the place of an error, in the result and in the code", () =>
      visit(link(main("    qubit q = |0>;\n    let r: cbit = measure(q);\n    X(q);")), async (page) => {
        await ended(page);
        assert.equal(await verdict(page), "1 error in the program");
        assert.equal(await page.textContent(".problem h2"), "Qubit 'q' used after measurement");
        assert.equal(await page.textContent(".kind"), "error[ownership] line 4, column 7");
        assert.deepEqual(await texts(page, ".excerpt th"), ["3", "4"]);
        assert.deepEqual(await texts(page, ".excerpt mark"), ["q", "q"]);
        assert.equal(await page.textContent(".excerpt .label"), "measured here");
        assert.equal(await page.textContent(".cm-line .at-error"), "q");
        assert.equal(await page.textContent(".cm-line .at-related"), "q");
        assert.equal(await page.textContent(".bad-line"), "    X(q);");
        // The place is a link to the code, also after a line was added above it.
        await page.click(".cm-line >> nth=0");
        await page.keyboard.press("ControlOrMeta+Home");
        await page.keyboard.insertText("// one more line\n");
        assert.equal(await page.isVisible("#result .stale"), true);
        await page.click(".kind .place");
        await page.keyboard.insertText("CLICKED");
        assert.match(await program(page), /X\(CLICKED\);/);
      })),

    it("has the library, but no other files", async () => {
      const ghz = "    qreg q[3] = |000>;\n    states::ghz3(q);\n    cbit c = measure(q[0]);";
      await visit(link(`import std::states;\n${main(ghz)}`), async (page) => {
        await ended(page);
        assert.equal(await verdict(page), "Valid, with no promises to check");
        assert.equal(await page.textContent(".cm-line >> nth=0"), "import std::states;");
      });
      await visit(link(`import "lib/adders.qc";\n${main("")}`), async (page) => {
        await ended(page);
        assert.equal(await page.textContent(".problem h2"), "The playground has only one file");
        assert.equal(await page.textContent(".kind"), "error[import] line 1, column 8");
        assert.deepEqual(await texts(page, ".excerpt mark"), ['"lib/adders.qc"']);
      });
      // The other place of this error is in a file that the page does not show.
      const own = "    qreg q[3] = |000>;\n    gates::_ccz_by_phases(q[0], q[1], q[2]);";
      await visit(link(`import std::gates;\n${main(own)}`), async (page) => {
        await ended(page);
        assert.equal(await page.textContent(".problem h2"), "'_ccz_by_phases' is private to `std::gates`");
        assert.deepEqual(await texts(page, ".excerpt th"), ["4"]);
        assert.equal(await page.textContent(".cm-line .at-error"), "gates::_ccz_by_phases");
        assert.equal(await page.locator(".cm-line .at-related").count(), 0);
      });
    }),

    it("runs with the keyboard and with the button", () =>
      visit(server.page, async (page) => {
        await ended(page);
        await type(page, main("    qubit q = |1>;\n    let r: cbit = measure(q);"));
        assert.equal(await page.isVisible("#result .stale"), true);
        assert.equal(await verdict(page), "All 3 promises kept", "not run yet");
        await page.keyboard.press("ControlOrMeta+Enter");
        await waitFor(page, "Valid, with no promises to check");
        assert.equal(await page.isVisible("#result .stale"), false);
        assert.deepEqual(await texts(page, ".outcomes tbody th"), ["1"]);
        assert.deepEqual(await texts(page, ".outcomes .share"), ["100%"]);
        assert.equal(await page.locator(".states").count(), 0, "nothing is left to show");
        await type(page, "fn main() -> int { return 0; ");
        await page.click("#run");
        await waitFor(page, "1 error in the program");
      })),

    it("shows the rest of the state after a measurement", () =>
      visit(link(STARTER.replace("// let first", "let first")), async (page) => {
        await ended(page);
        assert.deepEqual(await texts(page, ".outcomes tbody th"), ["0", "1"]);
        assert.deepEqual(await texts(page, ".states .group"), ["If the result is 0", "If the result is 1"]);
        assert.deepEqual(await texts(page, ".states tbody tr:not(.group) th"), ["|0>", "|1>"]);
      })),

    it("keeps a long list short", () => {
      const body = `    qreg q[10] = |${"0".repeat(10)}>;\n    H(q);\n    mut cbit c[10];\n    for i in range(0, 10) {\n        c[i] = measure(q[i]);\n    }`;
      return visit(link(main(body)), async (page) => {
        await ended(page);
        assert.equal(await page.locator(".outcomes tbody th:visible").count(), 16);
        assert.equal(await page.textContent(".more"), "Show the 256 most likely of 1,024 results");
        await page.click(".more");
        assert.equal(await page.locator(".outcomes tbody th:visible").count(), 256);
      });
    }),

    it("puts the program in a link that opens as the same program", () =>
      visit(
        server.page,
        async (page) => {
          await ended(page);
          const source = `// Grüße, 量子, 🐈\n${main("    qubit q = |1>;\n    let r: cbit = measure(q);")}`;
          await type(page, source);
          await page.click("#share");
          await page.waitForFunction(() => document.querySelector("#share").textContent === "Copied");
          const address = page.url();
          if (chromium) assert.equal(await page.evaluate(() => navigator.clipboard.readText()), address);
          await visit(address, async (other) => {
            await ended(other);
            assert.equal(await program(other), source);
            assert.deepEqual(await texts(other, ".outcomes tbody th"), ["1"]);
          });
          // The address follows the program, so a reload loses nothing.
          await type(page, main("    qubit other = |0>;"));
          await page.waitForFunction((old) => location.href !== old, address);
          await page.reload();
          await ended(page);
          assert.match(await program(page), /qubit other/);
        },
        chromium ? { permissions: ["clipboard-read", "clipboard-write"] } : {},
      )),

    it("says so if the browser does not allow copying", () =>
      visit("about:blank", async (page) => {
        await page.addInitScript(() => Object.defineProperty(navigator, "clipboard", { value: undefined }));
        await page.goto(server.page);
        await ended(page);
        await page.click("#share");
        await page.getByText("The link is in the address bar.").waitFor();
      }, { expected: [/about:blank/] })),

    it("starts again at once if it is run during a run", () =>
      visit(link(LONG), async (page) => {
        await page.getByText("Simulating the program").waitFor();
        await page.evaluate(() => {
          globalThis.seen = [];
          const note = () => globalThis.seen.push(document.querySelector("#result").textContent);
          new MutationObserver(note).observe(document.querySelector("#result"), { childList: true });
        });
        await type(page, STARTER);
        await page.keyboard.press("ControlOrMeta+Enter");
        await waitFor(page, "All 3 promises kept");
        const seen = await page.evaluate(() => globalThis.seen);
        assert.ok(seen.length > 0 && !seen.some((text) => /stopped/i.test(text)), seen.join("\n"));
      })),

    it("does not put a very long program in a link", () =>
      visit(server.page, async (page) => {
        await ended(page);
        await type(page, `// ${"long ".repeat(11_000)}\n${main("")}`);
        await page.click("#share");
        assert.match(await page.textContent("#notice"), /too long for a link/);
        assert.equal(await page.textContent("#share"), "Copy link");
        assert.equal(new URL(page.url()).hash, "");
      })),

    it("says so if a link is damaged, and opens another link in the same tab", () =>
      visit(`${server.page}#code=broken!`, async (page) => {
        await ended(page);
        assert.match(await page.textContent("#notice"), /damaged or incomplete/);
        assert.equal(await verdict(page), "All 3 promises kept");
        await page.evaluate((address) => (location.href = address), link(BROKEN));
        await waitFor(page, "1 of 3 promises broken");
      })),

    it("resets to the example, and undoes that", () =>
      visit(link(BROKEN), async (page) => {
        await ended(page);
        await page.click("#reset");
        await waitFor(page, "All 3 promises kept");
        assert.equal(await program(page), STARTER);
        await page.waitForFunction(() => location.hash === "");
        await page.click("#notice button >> nth=0");
        await waitFor(page, "1 of 3 promises broken");
        assert.equal(await program(page), BROKEN);
      })),

    it("recovers from a crash of the compiler", () =>
      visit(server.page, async (page) => {
        await ended(page);
        // Fail inside the module, where a real crash comes from.
        const [worker] = page.workers();
        await worker.evaluate(() => {
          JSON.parse = () => {
            throw new WebAssembly.RuntimeError("unreachable");
          };
        });
        await page.click("#run");
        await waitFor(page, "The compiler crashed and has been restarted");
        assert.equal(await page.textContent(".failure pre"), "unreachable");
        assert.match(await page.getAttribute(".failure a", "href"), /^https:\/\/github\.com\/Asmodeus14\/qclang\/issues\/new\?/);
        assert.equal(await page.locator(".cm-editor .signs .icon.kept").count(), 1, "only the hidden spacer");
        assert.equal(await program(page), STARTER);
        await page.click("#run");
        await waitFor(page, "All 3 promises kept");
      })),

    it("recovers if the worker fails between two runs", () =>
      visit(server.page, async (page) => {
        await ended(page);
        const [worker] = page.workers();
        await worker.evaluate(() => {
          setTimeout(() => {
            throw new Error("out of memory");
          });
        });
        await page.waitForTimeout(300);
        await page.click("#run");
        await waitFor(page, "All 3 promises kept");
      }, { expected: [/out of memory/] })),

    it("says so if the compiler cannot be loaded, and tries again", () =>
      visit("about:blank", async (page) => {
        await page.route("**/*.wasm", (route) => route.abort());
        await page.goto(server.page);
        await waitFor(page, "The compiler could not be loaded");
        await page.unroute("**/*.wasm");
        await page.click(".again");
        await waitFor(page, "All 3 promises kept");
      }, { expected: [/about:blank/, /Failed to load resource|ERR_FAILED|access control/] })),

    it("stays usable during a long run, which can be stopped", () =>
      visit("about:blank", async (page) => {
        // The longest time between two frames, from the start.
        await page.addInitScript(() => {
          let last = performance.now();
          globalThis.slowest = 0;
          requestAnimationFrame(function frame(now) {
            globalThis.slowest = Math.max(globalThis.slowest, now - last);
            last = now;
            requestAnimationFrame(frame);
          });
        });
        await page.goto(link(LONG));
        // The answer of the check does not wait for the simulation.
        await page.getByText("Simulating the program").waitFor();
        assert.equal(await verdict(page), "Valid, with no promises to check");
        await page.waitForTimeout(500);
        assert.equal(await page.textContent("#run"), "Stop", "still running");
        const slowest = await page.evaluate(() => globalThis.slowest);
        assert.ok(slowest > 0 && slowest < 500, `the page stood still for ${slowest} ms`);
        await page.click("#run");
        assert.match(await page.textContent(".failure"), /^You stopped the simulation/);
        assert.equal(await verdict(page), "Valid, with no promises to check");
        await type(page, STARTER);
        await page.keyboard.press("ControlOrMeta+Enter");
        await waitFor(page, "All 3 promises kept");
      }, { expected: [/about:blank/] })),

    it("marks the right place if the program changes during the run", () =>
      visit(server.page, async (page) => {
        await ended(page);
        const slow = LONG.replace("fn main", "fn f(a: qubit) -> qubit\n    given 0 expect 1: 100%\n{\n    return a;\n}\n\nfn main");
        await type(page, slow);
        await page.keyboard.press("ControlOrMeta+Home");
        await page.keyboard.press("ControlOrMeta+Enter");
        await page.keyboard.insertText("// above\n// above\n");
        await page.waitForSelector(".bad-line");
        assert.equal(await page.textContent(".bad-line"), "    given 0 expect 1: 100%");
      })),

    it("survives the deepest programs that the compiler accepts", async () => {
      // The stack of a worker is smaller than that of a program, and each browser has its own.
      const repeat = (text, n) => text.repeat(n);
      const sum = `let x: int = 1${repeat(" + 1", 1000)};`;
      // Calls inside blocks inside calls, with the longest sum at the bottom.
      const chain = (blocks) => {
        let source = `fn f0(q: qubit) -> qubit { H(q); ${sum} return q; }\n`;
        for (let i = 1; i <= 62; i++) {
          source += `fn f${i}(q: qubit) -> qubit { ${repeat("if (true) { ", blocks)}let r: qubit = f${i - 1}(q); return r; ${repeat("} ", blocks)}return q; }\n`;
        }
        return source + main("    qubit q = |0>;\n    let r: qubit = f62(q);");
      };
      const deep = {
        brackets: main(`let x: int = ${repeat("(", 198)}1${repeat(")", 198)};`),
        signs: main(`let x: int = ${repeat("- ", 190)}1;`),
        blocks: main(repeat("if (true) { ", 190) + repeat("} ", 190)),
        sums: main(`let x: int = ${repeat("(", 150)}1${repeat(" + 1)", 150)}${repeat(" + 1", 850)};`),
        calls: chain(6),
      };
      const tooDeep = { "more brackets": main(`let x: int = ${repeat("(", 20_000)}1;`), "more calls": chain(14) };
      await visit(server.page, async (page) => {
        await ended(page);
        for (const [title, source] of Object.entries({ ...deep, ...tooDeep })) {
          await page.evaluate((address) => {
            document.querySelector("#heard").textContent = "";
            location.href = address;
          }, link(source));
          await ended(page);
          const expected = title in deep ? /^Valid/ : /^1 error in the program$/;
          assert.match(await verdict(page), expected, title);
        }
      });
    }),

    it("shows code as text", () => {
      const attack = `<img src=x onerror=alert(1)>`;
      const source = `// ${attack}\nfn main() -> int {\n    let x: string = "${attack}"; ${attack} ${attack}\n    return 0;\n}\n`;
      return visit(link(source), async (page) => {
        await ended(page);
        assert.match(await page.textContent(".excerpt"), /<img src=x/);
        assert.equal(await page.locator("img").count(), 0);
      });
    }),

    it("fits a small screen", () =>
      visit(
        link(BROKEN),
        async (page) => {
          await ended(page);
          const [content, screen] = await page.evaluate(() => [document.documentElement.scrollWidth, innerWidth]);
          assert.equal(content, screen, "no sideways scrolling");
          await page.click("#run");
          await page.waitForFunction(() => document.querySelector(".verdict").getBoundingClientRect().top < 400);
        },
        { viewport: { width: 360, height: 740 } },
      )),

    it("can be used without a mouse", () =>
      visit(server.page, async (page) => {
        await ended(page);
        await page.focus("#tab-result");
        await page.keyboard.press("ArrowRight");
        assert.equal(await page.isVisible("#qasm"), true);
        assert.equal(await page.evaluate(() => document.activeElement.id), "tab-qasm");
        await page.click(".cm-content");
        await page.keyboard.press("Escape");
        await page.keyboard.press("Tab");
        assert.equal(await page.evaluate(() => document.activeElement.closest(".cm-editor") === null), true);
      })),
  ];
  await Promise.all(tests);
});

// What each start does wrong is worked out by hand, as in compiler/tests/lessons.rs.
const QUARTERS = "00: 25%, 01: 25%, 10: 25%, 11: 25%";
const LESSONS = [
  {
    id: "one-qubit",
    title: "One qubit",
    badges: ["broken", "broken", "kept", "broken"],
    actual: ["|0>", "|0>", "|0> + |1>"],
  },
  {
    id: "entanglement",
    title: "Entanglement",
    badges: ["broken", "broken", "broken", "broken"],
    actual: ["00: 50%, 10: 50%", "|00> + |10>", "00: 100%", "|00>"],
  },
  {
    id: "teleportation",
    title: "Teleportation",
    badges: ["broken", "broken", "broken"],
    actual: ["|1>", "|0>", "|0> (50%) or |1> (50%)"],
  },
  {
    id: "deutsch-jozsa",
    title: "Deutsch-Jozsa",
    badges: ["broken", "broken", "broken", "broken"],
    actual: [QUARTERS, QUARTERS, QUARTERS, QUARTERS],
  },
  {
    id: "grover",
    title: "Grover",
    badges: ["broken", "kept", "broken", "broken", "broken"],
    actual: [QUARTERS, "|11>", "|10>", "|00>"],
  },
].map((lesson) => {
  const [start, solution] = ["start", "solution"].map((name) => read(`playground/src/lessons/${lesson.id}/${name}.qc`));
  const broken = lesson.badges.filter((badge) => badge === "broken").length;
  return { ...lesson, start, solution, broken: `${broken} of ${lesson.badges.length} promises broken` };
});
const [ONE_QUBIT, ENTANGLEMENT, TELEPORTATION, , GROVER] = LESSONS;
const lessonLink = ({ id }, source) => `${source ? link(source) : server.page}`.replace(/#|$/, source ? `#lesson=${id}&` : `#lesson=${id}`);
const open = (page, title) => page.getByRole("button", { name: title }).click();
const current = (page) => page.textContent(".places [aria-current]");
const complete = (page) => page.locator(".places .icon").count();
const hash = (page) => new URL(page.url()).hash;
/** The editor holds a whole lesson only if the window is tall. */
const tall = { viewport: { width: 1280, height: 2000 } };

test("the lessons", all, async (t) => {
  const it = (title, body) => t.test(title, body);
  const tests = [
    ...LESSONS.map((lesson, i) =>
      it(`${lesson.title}: the start breaks its promises, the solution keeps them`, () =>
        visit(lessonLink(lesson), async (page) => {
          await ended(page);
          assert.equal(await current(page), `${i + 1}${lesson.title}`);
          assert.equal(await page.title(), `${lesson.title} - QCLang playground`);
          assert.equal(await program(page), lesson.start);
          assert.equal(await verdict(page), lesson.broken);
          assert.deepEqual(await texts(page, ".badge"), lesson.badges);
          const actual = page.locator(".promises dt:text-is('Actual') + dd");
          assert.deepEqual(await actual.allTextContents(), lesson.actual);
          assert.equal(await page.locator(".problems").count(), 0, "no other errors");
          assert.equal(await complete(page), 0);

          // The solution is out of sight until someone asks for it, and does not touch the program.
          assert.equal(await page.isVisible("#tab-solution"), false);
          assert.equal((await page.textContent("body")).includes(lesson.solution), false);
          await page.click("text=Show solution");
          assert.equal(await page.textContent("#solution pre"), `${lesson.solution}\n`);
          assert.equal(await page.isVisible("#solution pre"), true);
          assert.equal(await program(page), lesson.start);
          await page.click("text=Hide solution");
          assert.equal(await page.isVisible("#tab-solution"), false);
          assert.equal(await page.isVisible("#solution"), false);
          assert.equal(await page.isVisible("#result"), true);

          await page.click("text=Show solution");
          await page.click("text=Put it in the editor");
          await waitFor(page, `All ${lesson.badges.length} promises kept`);
          assert.equal(await program(page), lesson.solution);
          assert.deepEqual(new Set(await texts(page, ".badge")), new Set(["kept"]));
          assert.equal(await page.locator(".problems").count(), 0);
          assert.match(await page.textContent(".news"), i < 4 ? /^Lesson complete/ : /^That was the last lesson/);
          assert.match(await page.textContent("#heard"), /Lesson complete$/);
          assert.equal(await complete(page), 1);
          await page.click("text=Undo");
          await waitFor(page, lesson.broken);
          assert.equal(await program(page), lesson.start);
          assert.equal(await complete(page), 1, "it stays complete");
        }, tall)),
    ),

    it("explains each lesson in at most 8 lines", async () => {
      for (const width of [1100, 1280]) {
        await visit(server.page, async (page) => {
          await ended(page);
          for (const { title } of LESSONS) {
            await open(page, title);
            const lines = await page.evaluate(() =>
              [...document.querySelectorAll("#lesson p")]
                .map((p) => p.getBoundingClientRect().height / parseFloat(getComputedStyle(p).lineHeight))
                .reduce((a, b) => a + b),
            );
            assert.ok(lines > 2 && lines < 8.5, `${title}: ${lines} lines at ${width}`);
          }
        }, { viewport: { width, height: 800 } });
      }
    }),

    it("leads from one lesson to the next, and then to the scratchpad", () =>
      visit(lessonLink(ONE_QUBIT), async (page) => {
        for (const [i, lesson] of LESSONS.entries()) {
          await waitFor(page, lesson.broken);
          assert.equal(await current(page), `${i + 1}${lesson.title}`);
          assert.equal(hash(page), `#lesson=${lesson.id}`);
          await type(page, lesson.solution);
          await page.keyboard.press("ControlOrMeta+Enter");
          await page.click(".next");
        }
        await waitFor(page, "All 3 promises kept");
        assert.equal(await current(page), "Scratchpad");
        assert.equal(await page.isVisible("#lesson"), false);
        assert.equal(hash(page), "");
        assert.equal(await complete(page), 5);
      })),

    it("keeps the program of every lesson and of the scratchpad", () =>
      visit(server.page, async (page) => {
        await ended(page);
        const mine = { Scratchpad: main("    // scratch"), Entanglement: main("    // lesson 2"), Grover: main("    // lesson 5") };
        const all = async (when) => {
          for (const [title, source] of Object.entries(mine)) {
            await open(page, title);
            assert.equal(await program(page), source, `${title} ${when}`);
          }
        };
        for (const [title, source] of Object.entries(mine)) {
          await open(page, title);
          await type(page, source);
        }
        await all("after switching");
        await open(page, "One qubit");
        assert.equal(await program(page), ONE_QUBIT.start);
        await page.keyboard.press("ControlOrMeta+z");
        await page.click(".cm-content");
        await page.keyboard.press("ControlOrMeta+z");
        assert.equal(await program(page), ONE_QUBIT.start, "undo stays in the lesson");
        await open(page, "Entanglement");
        await page.click(".cm-content");
        await page.keyboard.press("ControlOrMeta+z");
        assert.equal(await program(page), ENTANGLEMENT.start, "undo still works after switching");
        await type(page, mine.Entanglement);
        await page.reload();
        await ended(page);
        assert.equal(await current(page), "2Entanglement");
        await all("after a reload");
        assert.equal(await page.locator("#notice p").count(), 0);
        // A new visit, without anything in the address.
        await page.goto("about:blank");
        await page.goto(server.page);
        await ended(page);
        await all("on a new visit");
      }, { ...tall, expected: [/about:blank/] })),

    it("goes back and forward between lessons", () =>
      visit(server.page, async (page) => {
        await ended(page);
        await open(page, "Teleportation");
        await waitFor(page, TELEPORTATION.broken);
        await type(page, main("    // mine"));
        await open(page, "Grover");
        await page.goBack();
        await waitFor(page, "Valid, with no promises to check");
        assert.equal(await current(page), "3Teleportation");
        assert.equal(await program(page), main("    // mine"));
        await page.goBack();
        await waitFor(page, "All 3 promises kept");
        assert.equal(await current(page), "Scratchpad");
        assert.equal(await program(page), STARTER);
        await page.goForward();
        await page.goForward();
        await waitFor(page, GROVER.broken);
        assert.equal(await current(page), "5Grover");
      })),

    it("resets a lesson, and undoes that", () =>
      visit(lessonLink(ENTANGLEMENT), async (page) => {
        await ended(page);
        assert.equal(await page.textContent("#reset"), "Reset lesson");
        assert.equal(await page.isDisabled("#reset"), true);
        const mine = ENTANGLEMENT.start.replace("// Connect a and b here.", "CNOT(a, b);");
        await type(page, mine);
        await page.keyboard.press("ControlOrMeta+Enter");
        await waitFor(page, "2 of 4 promises broken");
        await page.click("#reset");
        await waitFor(page, ENTANGLEMENT.broken);
        assert.equal(await program(page), ENTANGLEMENT.start);
        await page.waitForFunction(() => location.hash === "#lesson=entanglement");
        await page.click("text=Undo");
        await waitFor(page, "2 of 4 promises broken");
        assert.equal(await program(page), mine);
        await open(page, "Scratchpad");
        assert.equal(await page.textContent("#reset"), "Reset");
      }, tall)),

    it("shares a lesson with its program", async () => {
      let address;
      await visit(lessonLink(ENTANGLEMENT), async (page) => {
        await ended(page);
        await type(page, ENTANGLEMENT.solution);
        await page.waitForFunction(() => location.hash.includes("&code="));
        address = page.url();
      });
      assert.equal(address.includes("#lesson=entanglement&code="), true);
      await visit(address, async (page) => {
        await ended(page);
        assert.equal(await current(page), "2Entanglementcomplete");
        assert.equal(await verdict(page), "All 4 promises kept");
        assert.equal(await program(page), ENTANGLEMENT.solution);
        await page.click("#reset");
        await waitFor(page, ENTANGLEMENT.broken);
      }, tall);
    }),

    it("never loses a program to one from a link", () =>
      visit(server.page, async (page) => {
        await ended(page);
        const [mine, first, second] = ["mine", "first", "second"].map((name) => main(`    // ${name}`));
        const follow = async (source) => {
          await page.evaluate((address) => (location.href = address), link(source));
          await page.waitForFunction((text) => document.querySelector(".cm-content").textContent.includes(text), source.split("\n")[1]);
        };
        await type(page, mine);
        await follow(first);
        // Looking at it changes nothing.
        assert.match(await page.textContent("#notice"), /took the place of yours/);
        await page.click("text=Bring mine back");
        assert.equal(await program(page), mine);
        assert.equal(await page.locator("#notice p").count(), 0);
        await page.waitForFunction((address) => location.hash !== "" && location.href !== address, link(first));
        // Changing it does, and then another one comes.
        await follow(first);
        await page.click(".cm-content");
        await page.keyboard.press("ControlOrMeta+Home");
        await page.keyboard.insertText("// changed\n");
        await follow(second);
        await page.click(".cm-content");
        await page.keyboard.press("ControlOrMeta+Home");
        await page.keyboard.insertText("// changed\n");
        await page.waitForFunction(() => location.hash !== "");
        await page.reload();
        await ended(page);
        assert.equal(await program(page), `// changed\n${second}`);
        await page.click("text=Bring mine back");
        assert.equal(await program(page), `// changed\n${first}`);
        assert.match(await page.textContent("#notice"), /older program of yours/);
        await page.click("text=Bring mine back");
        assert.equal(await program(page), mine);
        assert.equal(await page.locator("#notice p").count(), 0);
      })),

    it("keeps what was typed right before a reload", () =>
      visit(lessonLink(GROVER), async (page) => {
        await ended(page);
        await type(page, main("    // one"));
        await page.waitForFunction(() => location.hash.includes("&code="));
        await type(page, main("    // two"));
        // At once, not only when the new program is in the address.
        await page.waitForURL(({ hash }) => hash === "#lesson=grover");
        await page.reload();
        await ended(page);
        assert.equal(await program(page), main("    // two"));
        assert.equal(await page.locator("#notice p").count(), 0);
      })),

    it("is not complete without the promises of the lesson", () =>
      visit(lessonLink(ONE_QUBIT), async (page) => {
        await ended(page);
        const cheat = ONE_QUBIT.start.split("\n").filter((line) => !/^ +given/.test(line)).join("\n");
        await type(page, cheat);
        await page.keyboard.press("ControlOrMeta+Enter");
        await waitFor(page, "Valid, with no promises to check");
        assert.match(await page.textContent(".news"), /promise of this lesson is missing or changed/);
        assert.equal(await complete(page), 0);
      })),

    it("says so if there is no such lesson", () =>
      visit(`${server.page}#lesson=shor`, async (page) => {
        await ended(page);
        assert.match(await page.textContent("#notice"), /no such lesson/);
        assert.equal(await current(page), "Scratchpad");
        assert.equal(await verdict(page), "All 3 promises kept");
      })),

    it("works in a browser that stores nothing", () =>
      visit("about:blank", async (page) => {
        await page.addInitScript(() => {
          Object.defineProperty(globalThis, "localStorage", {
            get() {
              throw new DOMException("denied", "SecurityError");
            },
          });
        });
        await page.goto(lessonLink(GROVER));
        await ended(page);
        await type(page, main("    // mine"));
        await open(page, "Scratchpad");
        await waitFor(page, "All 3 promises kept");
        await open(page, "Grover");
        assert.equal(await program(page), main("    // mine"));
      }, { expected: [/about:blank/] })),

    it("fits a small screen", () =>
      visit(lessonLink(TELEPORTATION), async (page) => {
        await ended(page);
        const fits = async () => {
          const [content, screen] = await page.evaluate(() => [document.documentElement.scrollWidth, innerWidth]);
          assert.equal(content, screen, "no sideways scrolling");
          const box = await page.locator(".places [aria-current]").boundingBox();
          assert.ok(box.x >= 0 && box.x + box.width <= 360, `the lesson is in view: ${JSON.stringify(box)}`);
        };
        await fits();
        await page.click("text=Show solution");
        await page.waitForFunction(() => document.querySelector("#solution").getBoundingClientRect().top < 400);
        await fits();
        await page.click("text=Put it in the editor");
        await page.click(".next");
        await waitFor(page, "4 of 4 promises broken");
        assert.equal(await page.evaluate(() => scrollY), 0, "the next lesson starts at the top");
        await fits();
        await open(page, "Grover");
        await fits();
      }, { viewport: { width: 360, height: 740 } })),

    it("can be used without a mouse", () =>
      visit(server.page, async (page) => {
        await ended(page);
        const focused = () => page.evaluate(() => document.activeElement.textContent);
        await page.getByRole("button", { name: "One qubit" }).focus();
        await page.keyboard.press("Enter");
        await waitFor(page, ONE_QUBIT.broken);
        assert.equal(await focused(), "1One qubit");
        await page.focus("#toggle-solution");
        await page.keyboard.press("Enter");
        assert.equal(await focused(), "Hide solution");
        assert.equal(await page.getAttribute("#toggle-solution", "aria-expanded"), "true");
        await page.focus("#tab-solution");
        await page.keyboard.press("ArrowRight");
        assert.equal(await focused(), "Result");
        await page.keyboard.press("ArrowLeft");
        assert.equal(await focused(), "Solution");
        await page.focus("#solution .copy");
        await page.keyboard.press("Enter");
        await waitFor(page, "All 4 promises kept");
        await page.focus(".next");
        await page.keyboard.press("Enter");
        assert.equal(await focused(), "2Entanglement");
      })),
  ];
  await Promise.all(tests);
});

test("every program of the repository gives the same on the page as in the compiler", all, async () => {
  compiler.initSync({ module: readFileSync(new URL("wasm/pkg/qclang_wasm_bg.wasm", ROOT)) });
  const files = ["benchmarks", "compiler/tests", "examples", "tests"].flatMap((folder) =>
    readdirSync(new URL(`${folder}/`, ROOT), { recursive: true })
      .map((file) => `${folder}/${file.replaceAll("\\", "/")}`)
      .filter((file) => file.endsWith(".qc") && !file.includes("/target/") && !file.includes("/.reproduce/")),
  );
  assert.ok(files.length >= 100, `${files.length} programs`);
  const next = files.values();
  const one = () =>
    visit(server.page, async (page) => {
      await ended(page);
      for (const file of next) {
        const source = read(file);
        const [check, simulation] = [compiler.check_and_compile(source), compiler.simulate(source)];
        await page.evaluate((address) => {
          document.querySelector("#heard").textContent = "";
          location.href = address;
        }, link(source));
        await ended(page);
        assert.deepEqual(await texts(page, ".badge"), check.promises.map((promise) => promise.status), file);
        const shown = await page.textContent("#result");
        for (const { message, hint, expected, actual } of check.diagnostics) {
          for (const text of [message, hint, expected, actual]) {
            // The badge says it already.
            if (text && !/^'\w+' does not do what it promises$/.test(text)) assert.ok(shown.includes(text), `${file}: ${text}`);
          }
        }
        const results = simulation.ok ? simulation.outcomes.filter(({ bits }) => bits !== "") : [];
        assert.deepEqual(await texts(page, ".outcomes tbody th"), results.map(({ bits }) => bits), file);
        assert.equal(await page.locator(".qasm").count(), check.qasm === null ? 0 : 1, file);
        if (check.qasm !== null) assert.equal(await page.textContent(".qasm"), check.qasm, file);
      }
    });
  await Promise.all([one(), one(), one(), one()]);
});
