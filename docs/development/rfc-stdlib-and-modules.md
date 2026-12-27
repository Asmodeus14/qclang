# RFC: modules and a standard library

**Status:** proposal of 27 December 2026. Only step 1 has code. Nothing else on this page works yet, unless it says so.

QCLang programs are single files, and every program starts from zero. In the [bug contest](../../benchmarks/stage3/RESULTS.md), eleven of 20 programs had to build a Toffoli or a controlled rotation before they could begin. This page plans two things that belong together: programs with several files, and a library `std` that comes with the compiler.

## Summary

1. `std` lives in this repository and is part of the compiler program. It works offline, and it has no version of its own.
2. The steps are: [core gates](#step-1-core-gates-st-4), [named registers](#step-2-named-registers-st-1), [modules](#step-3-modules), then [the library](#step-4-the-library).
3. Functions of another file are always called with the name of the file in front: `states::bell(a, b)`. So a new library function can never change what an old program means.
4. Every library function has a [promise](../language/promises.md), and CI checks all of them on every change.
5. Generics, `controlled` and `adjoint`, register slices, and a package manifest [wait](#step-5-what-waits-and-for-what) until something specific needs them.

## Where things stand

Checked on 27 December 2026 against `master` at `268467e`.

### Roadmap

| Task | State |
|---|---|
| Stages 1 to 5 | Done. Stage 3 did not reach its pass mark: 19 bugs, Guppy and Q# 20 |
| IM-1 Source spans, IM-2 CI and releases | Done. [#9](https://github.com/Asmodeus14/qclang/issues/9) is left |
| IM-3 Remove unused IR operations | Open |
| **ST-1 Named registers in the output** | Open, step 2 here |
| ST-2 Function inlining, ST-3 `if` on a measurement | Done |
| **ST-4 Gates and constants** | Gates in [#34](https://github.com/Asmodeus14/qclang/pull/34), step 1 here. `U` and `PI` are open |
| ST-5 Textual IR | Open |
| MT-1 Circuit DAG, MT-2 Resource estimation | Open |
| MT-3 OpenQASM 3, MT-4 Qiskit provider | Done. Real hardware is untested |
| MT-5 Developer experience | Error messages done. VS Code grammar and multi-line REPL open |
| LT-1 Borrowed and sized quantum types, LT-2 `controlled` and `adjoint` | Open, step 5 here |
| LT-3 QIR export, LT-4 Hardware-aware compilation, LT-6 Language server | Open |
| **LT-5 Modules and packages** | Open. Modules are step 3 here |

### What the compiler can do

| Feature | Today |
|---|---|
| Several files, `import`, `use`, `mod` | No. The compiler takes one text. The first word that is not `fn`, `struct` or `type` at the top level is a syntax error |
| Namespaces, `a::b` | No. All functions of a program share one flat list, and names are case-sensitive |
| A file without `main` | An error, even for `qclang check`. So a library file cannot be checked alone |
| Sizes as parameters, `qreg[N]` | No. A size has to be a number |
| Register slices, `q[0:2]` | No |
| `controlled`, `adjoint`, own `gate` definitions | No. Functions exist and are pasted in at each call |
| Classical parameters | Yes: `angle: float`, `steps: int`. Promises can give them a value |
| Returning several qubits or bits | Yes, as a register or a tuple. There are no array types, so `cbit c[3]` cannot be returned, but `(cbit, cbit, cbit)` can |
| Reading a tuple | `result.0`. `let (a, b) = ...` is not supported |
| Remainder operator `%` | No |

One limit shapes the library more than all others. **A register element that is given to a function cannot be put back:**

```rust
let a: qubit = plus(q[0]);
return q;                    // error: use of moved quantum value 'q'
```

A function on single qubits, such as a full adder, can therefore not be applied along a register. Library functions have to take whole registers or a fixed list of qubits until [borrowed references](ROADMAP.md#lt-1-richer-quantum-type-system-phase-b) exist.

### What the contest programs had to build

| Gate | Programs that define it |
|---|---|
| Toffoli (`ccx`) | 5: B03, B11, B17, B18, B19 |
| `cp` | 3: B13, B14, B20 |
| `crz` | 2: B09, B13 |
| `crx`, `tdg`, `csx`, `csxdg` | 1: B12 |
| `cry`, `ch` | 1: B19 |

B02 also needs a controlled operation, and writes it out in place.

### What Qiskit can read

QCLang promises that other tools can read its output, so the library may only use what they really read. Tested with Python 3.12.4, Qiskit 2.6.3, `qiskit-qasm3-import` 0.6.0 and `openqasm3` 1.0.2:

| OpenQASM 3 | Result |
|---|---|
| `cz cy ch ccx cswap crx cry crz cp sdg tdg sx p` from `stdgates.inc` | All 13 load, each with exactly the expected matrix |
| `if`/`else` on one bit, `reset`, `ctrl @`, `inv @`, forward slices | Load |
| `def` | Error: [importer issue 8](https://github.com/Qiskit/qiskit-qasm3-import/issues/8), open since 2023 |
| `uint` | Error: [issue 10](https://github.com/Qiskit/qiskit-qasm3-import/issues/10), open since 2023. `int` and `const` too |
| `for` with the variable as an index, `x q[i];` | Error |
| Reverse slice that ends at zero, `q[2:-1:0]` | **Loads, and the gates are gone:** [issue 69](https://github.com/Qiskit/qiskit-qasm3-import/issues/69), open |
| `gate g(theta, phi) ...` | **Loads, but `theta` and `phi` are exchanged.** Parameters get their values in alphabetical order. [Issue 70](https://github.com/Qiskit/qiskit-qasm3-import/issues/70) is fixed, but 0.6.0 is still the newest version on PyPI |
| A loose bit, `bit r;` | **Loads, but its result is missing from the counts.** `bit[1] r;` works |
| A register with the name of a gate or constant, `qubit[1] x;`, `bit[1] pi;` | Error |

### Why one repository

* **The library will change with the language.** Without sizes as parameters, there is a `ghz4` and no `ghz(n)`. When that changes, the compiler, the library and its tests have to change in one commit.
* **One version answers every question.** "Which `std` does this compiler have?" is `qclang --version`.
* **It stays offline.** `pip install qclang`, the single program and the playground need no download later.
* **A registry is a service.** It needs accounts, names, signatures and somebody who removes harmful packages. Nobody has asked for one, and there are no packages to put in.

This is worth another look when somebody outside this repository maintains a QCLang library that others use, or when a release of the compiler has to wait for the library.

## Rules for the output

These rules hold for everything that `std` and named registers emit:

1. **No `def`.** Functions are pasted in at each call, as today.
2. **No `gate` definitions** until a version of the importer with the fix for issue 70 is on PyPI, and `qclang run` can require it.
3. **No `uint`, no other classical variables, no loops.** They are evaluated by the compiler, as today.
4. **No slices.** Every operand is written out as `q[2]`.
5. **Registers only, no loose qubits or bits.** One qubit is `qubit[1] anc;`.
6. **No register with a name that OpenQASM or `stdgates.inc` already uses.**

A change that needs an exception adds a test that shows the construct in Qiskit, both that it loads and that it does the right thing. Loading alone is not enough, as the table shows.

## Step 1: core gates (ST-4)

[#34](https://github.com/Asmodeus14/qclang/pull/34) adds `Sdg Tdg SX P CY CZ CH CP CRX CRY CRZ CCX CSWAP` in every layer. All of them passed the import test above.

A function with the name of one of these gates replaces the gate in its program. Without this rule, the contest programs and other 0.3.0 programs that define their own `ccx` would stop working.

Left for later:

| What | Why it waits |
|---|---|
| `U(θ, φ, λ)` | It needs a decision about the global phase. In the specification of OpenQASM 3, `U`, `u3` and Qiskit's `u` have three different phases, but the importer reads all of them as Qiskit's `u`. `p(λ) q; ry(θ) q; p(φ) q;` is exactly Qiskit's `u` everywhere |
| `PI` | A constant and not a gate. It needs a rule for programs that have their own `PI` |

## Step 2: named registers (ST-1)

Library functions bring their own helper qubits. In the output, those are only numbers today:

```text
qubit[5] q;                 qubit[4] data;
bit[4] c;            ->     qubit[1] helper;
ccx q[0], q[1], q[4];       bit[4] result;
                            ccx data[0], data[1], helper[0];
```

* **Always a register.** A single `qubit anc` becomes `qubit[1] anc;` and a single `cbit r` becomes `bit[1] r;`. The roadmap planned `bit r;`, but Qiskit then drops the result from the counts without a message.
* **One list of names.** OpenQASM has a single scope for qubits, bits, gates and constants, and a function can be pasted in several times. A name that is taken gets a number: `anc`, `anc_2`, `anc_3`. Names of gates, keywords and constants (`x`, `p`, `input`, `pi`, `U`) count as taken.
* **The counts keep their order.** Qiskit joins several registers with the last one on the left, which is the order that a single register `c` has today. A test compares both.

**Done when** all golden files show the names of the program, `script/validate_qasm.py` and the Qiskit tests pass, and `qclang run` prints the same counts as before with every provider.

## Step 3: modules

### Syntax

```rust
import std::states;            // comes with the compiler
import "adders.qc";            // a file, relative to this one
import "lib/adders.qc" as wide;

fn main() -> int {
    qubit a = |0>;
    qubit b = |0>;
    let pair: (qubit, qubit) = states::bell(a, b);
    ...
}
```

* Imports stand at the top, before the first `fn`, `struct` or `type`.
* A module is named after its file, without `.qc`. If that is not a valid name, `as` is required.
* `import` is only special at the top level, where it is an error today. A variable called `import` keeps working, just as `given` does.
* Promises can use the same names: `expect same as states::bell`.
* The first version imports **functions only**. A function whose parameters or result use a `struct` of its own file cannot be called from another file, and the error says so.

There is no way to import a name without its module in front, neither all names nor single ones. It would save a few letters, but then a new function in `std` could collide with a function in somebody's program.

### Which name means what

| Written | Means |
|---|---|
| `bell(...)` | a function in the same file |
| `states::bell(...)` | the function `bell` in the module `states`, never a gate |
| `CCX(...)`, `ccx(...)` | the gate, unless **the same file** has a function with that name |

* **Nothing leaks in.** If a program defines its own `ccx`, the library still uses the gate. So the rule of step 1 becomes a rule for each file.
* **Nothing leaks out.** If `a.qc` imports `b.qc`, a program that imports only `a.qc` cannot call `b::f`.
* **Helpers stay private.** A function whose name begins with `_` can only be called in its own file.
* **One file is one module.** Two imports can reach the same file by different paths. It is still read once, and its promises are checked once.

### Cycles

Two files cannot import each other, directly or through others. Functions cannot be recursive either, so a cycle never helps, and forbidding it keeps the order of errors clear.

### Errors

All of them use the new tag `error[import]`, show the place, and end with exit status 1. The proposed texts:

| Situation | Message | Hint |
|---|---|---|
| No such file | cannot find `lib/adder.qc` | the path is relative to `main.qc`. Did you mean `lib/adders.qc`? |
| No such library module | `std` has no module 'state' | did you mean 'states'? |
| No such function | module 'states' has no function 'bel' | did you mean 'bell'? |
| Module not imported | module 'states' is not imported | add `import std::states;` at the top |
| Private function | '_carry' is private to `adders.qc` | functions that begin with `_` can only be called in their own file |
| Cycle | `a.qc` imports itself: `a.qc` -> `b.qc` -> `a.qc` | move the functions that both need into a third file |
| Same name twice | two modules are called 'adders' | give one of them another name: `import "lib/adders.qc" as ...;` |
| Import below a function | imports have to stand at the top of the file | move this line above the first `fn` |
| `main` in an imported file | `adders.qc` has a `main` function | only the program itself has a `main`. Move it into a file of its own |
| Absolute path or address | cannot import an absolute path | use a path relative to this file, so that the program works on other computers |
| Not a text file | `adders.qc` is not UTF-8 text | save the file as UTF-8 |
| File import in the playground | the playground has only one file | copy the functions into this program. `import std::...` works |

An error inside an imported file shows that file, and how the program got there:

```text
error[ownership]: qubit 'q' used after measurement
 --> lib/adders.qc:12:7
   |
11 |     cbit c = measure(q);
   |                      - measured here
12 |     H(q);
   |       ^
   |
   = note: imported at main.qc:2:8
   = hint: measurement consumes the qubit. Do this before measuring, or use a new qubit
```

### Promises of imported files

* **Your own files** are checked like the program itself, once per build.
* **`std` is not checked again** on your computer. Its text is part of the compiler program and cannot differ from what CI checked. `qclang test std` runs all of its promises for anyone who wants to see it.

### How the library gets to everyone

`std/*.qc` lies at the top of the repository. The compiler includes the files with `include_str!`, as its tests already do with `README.md`. That one place covers everything:

| Where | How | Offline |
|---|---|---|
| `qclang` for Windows and Linux | part of the program | Yes |
| `pip install qclang` | the wheel contains that same program | Yes |
| Playground, `wasm/` | part of the WebAssembly module | Yes, once the page is loaded |

There is no search path, no environment variable and no copy on disk, so a computer cannot have the wrong `std`. Files of the user need a small interface that turns a path into a text. The command line reads the disk, the tests use a list, and the playground answers every request with the error above.

Two things to watch: `cargo publish` and a Python source distribution do not pick up files outside `compiler/` by themselves. The project uses neither today. The library should also stay a small part of the WebAssembly module, because every visitor of the playground downloads it.

### Work in the compiler

* `Span` and `SourceLoc` know a line and a column, but no file. Both need a file number, and `Diagnostic::render` needs all texts instead of one. This is the largest part.
* A new pass reads the imports, finds the files, detects cycles, and gives every function its full name. The later phases then work as today.
* `Compiler::build(source, ...)` stays, for programs without files.
* `qclang check` accepts a file without `main`. `compile` and `run` still need one.
* The JSON of the WebAssembly interface gets a file name for each place.

**Done when** every row of the error table has a test with its complete text, a program with three files and one shared import compiles on Windows and Linux, `import std::...` works in the CLI, the wheel and the playground without a network, and every program in this repository still gives the same output as before.

## Step 4: the library

### Two tiers

**Tier 1** comes first. Everything in it fits into the limits for promises, so every function is proved for all inputs or for its one meaningful input.

| Module | Contents |
|---|---|
| `std::gates` | What `stdgates.inc` lacks: `ccz`, `csx`, `sxdg`, and gates with three controls (`c3x`) |
| `std::states` | `bell` (all four), `ghz3` to `ghz5`, `w3`, `uniform3` |
| `std::arithmetic` | `half_adder`, `full_adder`, `add2`, `add3`, `increment3`, `decrement3`, later small modular steps |
| `std::algorithms` | `teleport`, `superdense_coding`, `deutsch_jozsa2`, `bernstein_vazirani3`, `grover_diffuser2` and `3`, `qft3`, `inverse_qft3` |

**Tier 2** starts when tier 1 is complete and somebody uses it:

| Module | Contents | Limit |
|---|---|---|
| `std::qec` | Bit-flip and phase-flip code, then the Steane code with 7 qubits | Encoders with more than 10 input qubits can only be checked for one input, with up to 20 qubits in total |
| `std::hamiltonians` | Pauli gadgets such as `exp_zz(a, b, angle)`, small Trotter steps | Angles are checked for the values in the promise, not for all |

Sizes are part of the name (`qft3`) until sizes can be parameters. Two or three sizes of a function are enough. More copies would only have to be removed later.

### What it looks like

These functions already work with the gates of step 1:

```rust
// (a, b, carry, 0) -> (a, b, sum, carry out)
fn full_adder(a: qubit, b: qubit, carry: qubit, out: qubit) -> (qubit, qubit, qubit, qubit)
    given 0110 expect |0101>
    given 1110 expect |1111>
    given any expect exactly same as _by_majority
{
    CCX(a, b, out);
    CNOT(a, b);
    CCX(b, carry, out);
    CNOT(b, carry);
    CNOT(a, b);
    return (a, b, carry, out);
}

// The textbook way: carry out if at least two inputs are 1.
fn _by_majority(a: qubit, b: qubit, carry: qubit, out: qubit) -> (qubit, qubit, qubit, qubit) {
    CCX(a, b, out);
    CCX(a, carry, out);
    CCX(b, carry, out);
    CNOT(a, carry);
    CNOT(b, carry);
    return (a, b, carry, out);
}
```

The two single inputs are for the reader. The last promise covers all 16 inputs and every superposition of them, including phases.

To see whether this plan can work, 15 functions of both tiers were written as a test: `bell`, `uniform4`, `ghz4`, `w3`, `ccz`, `c3x`, `full_adder`, `increment3`, `add2`, `qft3`, `grover_diffuser3`, `bernstein_vazirani3`, `superdense_coding`, `exp_zz` and a corrected bit-flip code. All 56 promises hold. In the functions for states, arithmetic and algorithms, each of the 80 gates was also left out once, and a promise noticed every time. The bit-flip code did not pass this test: it returned only one of its three qubits, so two of its corrections had no effect on any result. A library version has to return all three.

### Rules for every function

A pull request that adds a function to `std` is ready when:

1. **It has a promise for every input.** `given any`, or `same as` a second implementation that works in another way. If the function has one meaningful input, such as `000` for a GHZ state, or more than 10 input qubits, single inputs are enough, and a comment says why.
2. **It uses `exactly`** if it does not measure and does not drop a qubit. Otherwise a wrong phase would only show up once somebody uses the function in a controlled operation.
3. **Every promise is checked.** "Promise not checked" is only a warning for users, but an error for `std`.
4. **Every gate matters.** A test leaves out one gate at a time, and a promise has to fail each time.
5. **`q[0]` is the digit on the left**, in promises, in names and in comments. For numbers it is the most significant bit: `|011>` is 3.
6. **Helper qubits end as they began**, or are measured.
7. **Qiskit agrees.** A small `main` calls the function. The output loads with `qiskit-qasm3-import` and gives the same state or the same counts.
8. **Nothing disappears silently.** What the function cannot do is an error or a sentence in its comment.
9. **It is documented:** one or two lines above the function, and an entry on the page of its module.
10. **It is one function**, with at most the helpers that only it needs.

Points 3, 4 and 7 are tests that run for the whole library, so contributors do not have to write them.

### Issues for library functions

When step 3 is finished, a form `.github/ISSUE_TEMPLATE/library_function.yml` can collect proposals. It is described here and not added yet:

| Field | Type | Required |
|---|---|---|
| Module | Choice: `std::gates`, `std::states`, `std::arithmetic`, `std::algorithms`, a new one | Yes |
| Signature | Code: the line with `fn` | Yes |
| Promises | Code: the lines with `given` and `expect` | Yes |
| What it is for | Text: one program that would use it | Yes |
| Source | Text: textbook, paper or documentation of another tool, for the circuit and the order of the qubits | Yes |
| Number of qubits | Text: inputs and helpers. More than 10 inputs need a reason | Yes |
| Do you want to write it? | Checkbox. As with all issues, this does not reserve it | No |

It would use the label `enhancement`, and a new label `std`.

## Step 5: what waits, and for what

| Feature | It starts when |
|---|---|
| **Borrowed qubits** (LT-1), so that `full_adder(&q[0], ...)` leaves `q` whole | the second function in `std::arithmetic` has to copy the gates of another one because it cannot call it. This is expected first |
| **Sizes as parameters** `qreg[N]` (LT-1) | three functions exist in three sizes each, or somebody needs a size that is missing. It needs a decision about promises: they can only be checked for sizes that are named |
| **`controlled` and `adjoint`** (LT-2) | `std` has three pairs such as `qft3` and `inverse_qft3` that are kept in step by hand |
| **Register slices** `q[0:2]` | sizes as parameters exist. Without them, a slice saves little |
| **Own `gate` definitions in the output** | the importer with the fix for issue 70 is on PyPI, and the output of a real program is too long to read |
| **A manifest `qclang.toml`** | a program needs code from another repository. Relative paths are enough inside one |
| **A registry** | see [Why one repository](#why-one-repository) |

## Open questions

* Should `import` accept `../`? This page says yes, because `examples/` could then use a shared file. The playground would refuse it like every other file.
* Should `qclang test std` be part of the command line, or only of the test suite?
* Is `states::bell` clear enough, or should the call repeat `std`: `std::states::bell`? The short form is less to read, and `as` solves collisions.

Comments are welcome in the [discussions](https://github.com/Asmodeus14/qclang/discussions).
