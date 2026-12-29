# QCLang for JavaScript

The QCLang compiler, promise checker and exact simulator as WebAssembly. Everything runs in the page: there is no server.

```js
import init, { check_and_compile, simulate } from "./pkg/qclang_wasm.js";

await init();
const result = check_and_compile(source);
if (result.ok) {
  console.log(result.qasm, simulate(source).outcomes);
} else {
  for (const error of result.diagnostics) console.log(error.text);
}
```

## Functions

Both take the source as a string and return plain objects. The full types are in [`src/types.d.ts`](src/types.d.ts), and in the generated `pkg/qclang_wasm.d.ts`.

**`check_and_compile(source)`** does the same as `qclang compile`, without `-O`.

| Field | |
|---|---|
| `ok` | false if there is an error |
| `qasm` | OpenQASM 3, or `null` |
| `promises_kept`, `promises_skipped` | A skipped promise is too large to simulate, and has a warning |
| `promises` | Every promise with its function, place and `status`: `kept`, `broken`, `skipped` or `invalid`. Empty if an error stops the check before the promises |
| `diagnostics` | Errors, or warnings if `ok`: `severity`, `kind`, `message`, `expected`, `actual`, `hint`, related places and the printed `text` |

Every place has `file`, `line`, `col` and `length`. `file` is `main.qc` for the program, and for example `std/gates.qc` for the library. Mark only places in `main.qc` in an editor. `line`, `col` and `length` are counted in characters as in the printed text. For an editor there are also `start` and `end`, counted in UTF-16 units like all strings in JavaScript.

**`simulate(source)`** runs `main` and returns exact results, not samples. It does not check promises, so a program with a broken promise can still be run.

| Field | |
|---|---|
| `ok` | false if the program has an error or is too large. Then there are only `diagnostics` |
| `outcomes` | How likely each measurement result is. The first digit is the first bit of the program, as in `expect`; Qiskit prints it last |
| `branches` | Each way in which the measurements can turn out, with the state of the qubits that were not measured |
| `outcome_count`, `branch_count`, `amplitude_count` | The complete numbers. The lists hold at most 256, 64 and 256 entries, the most likely ones |

## Good to know

* **Use a worker.** 20 qubits with 1,000 gates take a few seconds, and 20 measured qubits about 200 MB of memory.
* **After an exception, load the module again.** A program with an error never throws. If the compiler itself crashes, the call throws an `Error`, and later calls may not work.

## Build

Needs Rust, Node 20 and:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked    # the version in Cargo.lock
```

```bash
node wasm/build.mjs           # wasm/pkg: an ES module for a page or a worker
node wasm/build.mjs nodejs    # wasm/pkg-node: a CommonJS module for Node
```

See [Testing](../docs/development/testing.md#webassembly-tests) for the tests.
