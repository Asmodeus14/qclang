# Playground

Write QCLang in the browser, check its promises and see the exact quantum state. The compiler and the simulator are the WebAssembly module of [`wasm/`](../wasm/README.md), so there is no server and no program leaves the computer.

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

`dist/` contains only static files with relative addresses, so it works in any folder of any web server, such as `/qclang/` on GitHub Pages. It does not work when opened as a file, because browsers do not allow workers there.

## What it does

- **Run**, or Ctrl+Enter (⌘ Enter on a Mac), checks the promises, compiles and simulates. The output is shown even if a promise is broken. During a long run the button says **Stop**.
- **Copy link** copies the address. It always contains the current program, compressed, after the `#`. Browsers do not send that part to the server.
- **Reset** brings the example back and can be undone.
- Numbers are exact where they have a short form (`1/√2`, `6.25%`). All others start with `≈`.

## How it works

| File | |
|---|---|
| `src/worker.ts` | Runs the compiler and the simulator in a Web Worker, away from the page |
| `src/compiler.ts` | Starts the worker, and starts a new one after a crash or a stop |
| `src/results.ts` | Shows a run: the verdict, errors, promises, probabilities and states |
| `src/editor.ts`, `src/language.ts` | The editor ([CodeMirror](https://codemirror.net)), its marks and its colours |
| `src/numbers.ts` | Percentages, amplitudes and phases as text |
| `src/link.ts` | Programs in links |
| `src/main.ts` | Connects these with the buttons |

Black and white are for the page itself. Blue always means quantum: gates and states in the code, probabilities and phases in the result. Green, red, amber and grey only show how a check ended, always with a sign and a word.

A program from a link is only ever shown as text, and the page can load and contact nothing but its own files (`Content-Security-Policy` in `index.html`).

## Tests

```bash
npm run build
npm test
```

They open `dist/` in the installed Chrome, in a folder like on GitHub Pages: all statuses, links, stopping, crashes, the deepest programs that the compiler accepts, a small screen. Every `.qc` file of the repository must show the same as the compiler returns. For other browsers:

```bash
BROWSER=msedge npm test
npx playwright-core install firefox webkit    # WebKit is the engine of Safari
BROWSER=firefox npm test
BROWSER=webkit npm test
```
