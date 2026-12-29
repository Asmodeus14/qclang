# Playground

Learn QCLang in five short lessons or write your own programs, check their promises and see the exact quantum state, all in the browser. The compiler and the simulator are the WebAssembly module of [`wasm/`](../wasm/README.md), so there is no server and no program leaves the computer.

It is online at [asmodeus14.github.io/qclang/playground](https://asmodeus14.github.io/qclang/playground/).

## Preview

Needs Node 20.19 or newer, and the two tools for the [WebAssembly build](../wasm/README.md#build).

```bash
cd playground
npm ci
npm run wasm       # builds the compiler into wasm/pkg
npm run build      # writes the page to dist/
npm run preview    # http://localhost:4173
```

`npm run dev` shows changes to `src/` at once.

`dist/` contains only static files with relative addresses, so it works in any folder of any web server, such as `/qclang/playground/` on GitHub Pages. The links in its header, to the home page and the documentation, only work there. It does not work when opened as a file, because browsers do not allow workers there.

## What it does

- **Run**, or Ctrl+Enter (⌘ Enter on a Mac), checks the promises, compiles and simulates. The output is shown even if a promise is broken. During a long run the button says **Stop**.
- **Copy link** copies the address. It contains the lesson and the current program, compressed, after the `#`. Browsers do not send that part to the server.
- **Reset** brings the example or the start of the lesson back and can be undone.
- Numbers are exact where they have a short form (`1/√2`, `6.25%`). All others start with `≈`.

- A program is one file. [`import std::...`](../docs/language/standard-library.md) works, and importing another file is an error that says so.

## Lessons

One qubit, entanglement, teleportation, Deutsch-Jozsa and Grover. Each has a short explanation and a program whose promises are already written, but not kept. The student repairs the program until they are. The solutions need only `H`, `X`, `Z` and `CNOT`.

- **Show solution** opens the solution next to the program, with the new lines marked. The program changes only with **Put it in the editor**, which can be undone.
- A lesson is complete when all of its promises are there and kept.
- The scratchpad and every lesson have their own program and their own undo history. They stay in this browser (`localStorage`) after a reload.
- If a program from a link takes the place of someone's own, the page keeps that one and offers to bring it back.

The programs are in `src/lessons/<id>/start.qc` and `solution.qc`, the texts in `src/lessons.ts`. `compiler/tests/lessons.rs` checks that every start breaks exactly the promises that it should, and that every solution keeps all of them. The page tests check the same in the browser.

## How it works

| File | |
|---|---|
| `src/worker.ts` | Runs the compiler and the simulator in a Web Worker, away from the page |
| `src/compiler.ts` | Starts the worker, and starts a new one after a crash or a stop |
| `src/results.ts` | Shows a run: the verdict, errors, promises, probabilities and states |
| `src/editor.ts`, `src/language.ts` | The editor ([CodeMirror](https://codemirror.net)), its marks and its colours |
| `src/numbers.ts` | Percentages, amplitudes and phases as text |
| `src/link.ts` | Lessons and programs in links |
| `src/lessons.ts`, `src/lessonview.ts` | The lessons, and how the page shows them |
| `src/drafts.ts` | What someone has written, for each lesson and the scratchpad |
| `src/main.ts` | Connects these with the buttons |

Black and white are for the page itself. Blue always means quantum: gates and states in the code, probabilities and phases in the result. Green, red, amber and grey only show how a check ended, always with a sign and a word.

A program from a link is only ever shown as text, and the page can load and contact nothing but its own files (`Content-Security-Policy` in `index.html`).

## Tests

```bash
npm run build
npm test
```

They open `dist/` in the installed Chrome, in a folder like on GitHub Pages: all statuses, links, stopping, crashes, the deepest programs that the compiler accepts, a small screen, and the lessons with their starts, solutions and saved programs. Every `.qc` file of the repository must show the same as the compiler returns. For other browsers:

```bash
BROWSER=msedge npm test
npx playwright-core install firefox webkit    # WebKit is the engine of Safari
BROWSER=firefox npm test
BROWSER=webkit npm test
```

`tests/site.test.mjs` tests this page together with the home page and the documentation: how they lead to each other, the choice of light or dark, addresses that do not exist, and old links. Until December 2026 the playground was at `/qclang/`, so the home page forwards every address with `#code=` or `#lesson=` to it. First [put the site together](../website/README.md#the-whole-site), then:

```bash
npm run test:site
```

## Publishing

`.github/workflows/pages.yml` builds the page on every push to `master`, runs these tests and publishes it with the rest of the site on GitHub Pages. If a test fails, the last published page stays online. The workflow can also be started by hand in the Actions tab.

A fork has to turn Pages on once: Settings, Pages, Source: "GitHub Actions".
