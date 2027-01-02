# RFC: modules and a standard library

**Status:** proposal of 27 December 2026, changed on 28 and 29 December. The rules of steps 2, 3 and 4 are decided. Steps 1 to 4 have code: 1, 2 and 4 are in version 0.4.0, and [step 3](#step-3-modules) is in version 0.5.0. Of [step 5](#step-5-the-library), two functions exist. Nothing else on this page works yet, unless it says so.

Until version 0.4.1, QCLang programs were single files, and every program started from zero. In the [bug contest](../../benchmarks/stage3/RESULTS.md), eleven of 20 programs had to build a Toffoli or a controlled rotation before they could begin. This page plans two things that belong together: programs with several files, and a library `std` that comes with the compiler. The [plan for version 1.0](rfc-standalone-v1-architecture.md#what-this-changes-in-earlier-plans) goes on from here. Three points of this page changed with it, and are decided: [`pub`](#which-name-means-what) for functions that other files may call, `q[a..b]` for slices, and [when `qclang.toml` comes](#step-6-what-waits-and-for-what).

## Summary

1. `std` lives in this repository and is part of the compiler program. It works offline, and it has no version of its own.
2. The steps are: [core gates](#step-1-core-gates-st-4), [named registers](#step-2-named-registers-st-1), [modules](#step-3-modules), [`inout` parameters](#step-4-qubits-that-come-back-inout), then [the library](#step-5-the-library).
3. Functions of another file are always called with the name of the file in front: `states::bell(a, b);`. So a new library function can never change what an old program means.
4. Every library function has a [promise](../language/promises.md), and CI checks all of them on every change.
5. Generics, `controlled` and `adjoint`, and register slices [wait](#step-6-what-waits-and-for-what) until something specific needs them. The manifest `qclang.toml` comes last, after modules and `std` work without it. Its first part is in version 0.5.0.

## Where things stand

Checked on 27 December 2026 against `master` at `268467e`.

### Roadmap

| Task | State |
|---|---|
| Stages 1 to 5 | Done. Stage 3 did not reach its pass mark: 19 bugs, Guppy and Q# 20 |
| IM-1 Source spans, IM-2 CI and releases | Done. [#9](https://github.com/Asmodeus14/qclang/issues/9) is left |
| IM-3 Remove unused IR operations | Open |
| **ST-1 Named registers in the output** | Open, step 2 here (done since) |
| ST-2 Function inlining, ST-3 `if` on a measurement | Done |
| **ST-4 Gates and constants** | Gates in [#34](https://github.com/Asmodeus14/qclang/pull/34), step 1 here. `U` is done since. `PI` is open |
| ST-5 Textual IR | Open |
| MT-1 Circuit DAG, MT-2 Resource estimation | Open |
| MT-3 OpenQASM 3, MT-4 Qiskit provider | Done. Real hardware is untested |
| MT-5 Developer experience | Error messages done. VS Code grammar and multi-line REPL open |
| **LT-1 Borrowed and sized quantum types** | Open. Borrowing is step 4 here, sizes are in step 6 |
| LT-2 `controlled` and `adjoint` | Open, step 6 here |
| LT-3 QIR export, LT-4 Hardware-aware compilation, LT-6 Language server | Open |
| **LT-5 Modules and packages** | Open. Modules are step 3 here (done since) |

### What the compiler can do

| Feature | Today |
|---|---|
| Several files, `import`, `use`, `mod` | No. The compiler takes one text. The first word that is not `fn`, `struct` or `type` at the top level is a syntax error |
| Namespaces, `a::b` | No. All functions of a program share one flat list, and names are case-sensitive |
| A file without `main` | An error, even for `qclang check`. So a library file cannot be checked alone |
| Sizes as parameters, `qreg[N]` | No. A size has to be a number |
| Register slices, `q[0..2]` | No |
| `controlled`, `adjoint`, own `gate` definitions | No. Functions exist and are pasted in at each call |
| Functions that leave a qubit with the caller | No. Only gates do. A function takes its qubits away, and returns them under a new name |
| Classical parameters | Yes: `angle: float`, `steps: int`. Promises can give them a value |
| Returning several qubits or bits | Yes, as a register or a tuple. There are no array types, so `cbit c[3]` cannot be returned, but `(cbit, cbit, cbit)` can |
| Reading a tuple | `result.0`. `let (a, b) = ...` is not supported |
| Remainder operator `%` | No |

One limit shapes the library more than all others. **A register element that is given to a function cannot be put back:**

```rust
let a: qubit = plus(q[0]);
return q;                    // error: use of moved quantum value 'q'
```

A function on single qubits, such as a full adder, can therefore not be applied along a register. [Step 4](#step-4-qubits-that-come-back-inout) changes that, and therefore comes before the library.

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
| A bit register called `items`, `keys`, `ndim`, `shape`, `size`, `values` or `self` | Loads, but Qiskit's samplers stop with an error. As names for qubits they work |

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
6. **No register with a [reserved name](#when-a-name-is-taken):** one that OpenQASM or `stdgates.inc` already uses or, for bits, one that Qiskit's samplers refuse.
7. **Registers in the order in which the program creates them,** so that the counts do not change.

A change that needs an exception adds a test that shows the construct in Qiskit, both that it loads and that it does the right thing. Loading alone is not enough, as the table shows.

## Step 1: core gates (ST-4)

[#34](https://github.com/Asmodeus14/qclang/pull/34) adds `Sdg Tdg SX P CY CZ CH CP CRX CRY CRZ CCX CSWAP` in every layer. All of them passed the import test above.

A function with the name of one of these gates replaces the gate in its program. Without this rule, the contest programs and other 0.3.0 programs that define their own `ccx` would stop working.

Left for later:

| What | Why it waits |
|---|---|
| `U(θ, φ, λ)` (done since, [as described here](../language/quantum-operations.md#u-every-gate-on-one-qubit)) | It needs a decision about the global phase. In the specification of OpenQASM 3, `U`, `u3` and Qiskit's `u` have three different phases, but the importer reads all of them as Qiskit's `u`. `p(λ) q; ry(θ) q; p(φ) q;` is exactly Qiskit's `u` everywhere |
| `PI` | A constant and not a gate. It needs a rule for programs that have their own `PI` |

## Step 2: named registers (ST-1)

**Done** on 29 December 2026. [Registers](../runtime/execution-model.md#registers) describes the result.

Library functions bring their own helper qubits. In the output, those were only numbers:

```text
qubit[5] q;                 qubit[4] data;
bit[4] c;            ->     qubit[1] helper;
ccx q[0], q[1], q[4];       bit[4] result;
                            ccx data[0], data[1], helper[0];
```

Named registers become the only form of the output. There is no option for the old one.

### Which registers there are

* **One register for each variable that creates qubits or bits.** It has the name of that variable: `qubit anc = |0>;`, `cbit m = measure(q);` or `mut cbit out[3];`. A parameter or `let b: qubit = a;` creates nothing, so the qubit keeps its first name.
* **Always with a size.** A single `qubit anc` becomes `qubit[1] anc;` and a single `cbit r` becomes `bit[1] r;`. A bare `bit r;` is never written, because Qiskit drops its result from the counts without a message.
* **Bits without a variable** come from `return (measure(a), measure(b));`, from `if (measure(a) == 1)`, or from a `measure` inside a tuple, a struct or an argument. Neighbours share one register: `bit[2] c;`. They are neighbours if the program creates no other bit between them.
* **Qubits without a variable**, as in `f(|0>)`, follow the same rule with the name `q`.
* **If a function measures without a variable**, the first variable of the caller that takes the result gives the name: `cbit r = read(q);` becomes `bit[1] r;`. A `cbit m` inside the function keeps `m`.
* **In the order of the program.** First come all registers for qubits, then all registers for bits, each in the order in which the program creates them. Every qubit and bit keeps its position, so states and counts stay the same.

The order is the reason why unnamed bits are not collected in one register at the end. In a test with seven bits, Qiskit then counted `1100011` instead of `1001101`, with its statevector sampler, with Aer and with the Runtime sampler on a model of an IBM device.

### When a name is taken

OpenQASM has one list of names for qubits, bits, gates and constants. These rules apply from top to bottom:

1. **Reserved names** count as taken from the start: the keywords of OpenQASM, the gates of `stdgates.inc` (also `x`, `h`, `s`, `t`, `p` and `U`), and `pi`, `tau` and `euler`. For bits, also `items`, `keys`, `ndim`, `shape`, `size`, `values` and `self`: Qiskit loads such a register, but its samplers stop with an error.
2. **Names from the program** come first. In the order of the program, the first variable with a name gets it, and each later one gets the next free number: `anc`, `anc_2`, `anc_3`. With a reserved name, already the first one gets a number: `x_2`. A number is skipped if the program itself has a variable with that name.
3. **Unnamed bits** come last and get `c`, `c_2`, `c_3`. So a variable `c` always keeps its name, also if it is created after the unnamed bits.
4. **`A` and `esc_A`** count as the same name, because Qiskit reads a register `A` as `esc_A`, and stops if a program has both.

A declaration makes a new register every time it runs. That covers loops, functions that are called several times, and a name that is used again in an inner scope:

| Program | Registers |
|---|---|
| `cbit r = measure(a);` | `bit[1] r;` |
| `mut cbit out[3];` | `bit[3] out;` |
| `cbit first`, two unnamed bits, `cbit last` | `bit[1] first; bit[2] c; bit[1] last;` |
| two unnamed bits, then `cbit c` | `bit[2] c_2; bit[1] c;` |
| an unnamed bit, `cbit r`, an unnamed bit | `bit[1] c; bit[1] r; bit[1] c_2;` |
| `cbit m = measure(q[i]);` in a loop with three rounds | `bit[1] m; bit[1] m_2; bit[1] m_3;` |
| `cbit m` and `cbit n` in a loop with two rounds | `bit[1] m; bit[1] n; bit[1] m_2; bit[1] n_2;` |
| `cbit m` in a loop with two rounds, then `cbit m_2` | `bit[1] m; bit[1] m_3; bit[1] m_2;` |
| `cbit m`, and inside an `if` another `cbit m` | `bit[1] m; bit[1] m_2;` |
| `qubit x` | `qubit[1] x_2;` |

**Why a loop does not make one `bit[3] m;`:** with `m` and `n` in the same loop, that would change the order of the counts. It could only work while `m` is alone, and a second measurement would then turn one register into many. Whoever wants one register can already say so: `mut cbit m[3];` and `m[i] = measure(q[i]);` give `bit[3] m;`.

The names are given before `-O`, so they are the same with and without it.

These rules were tried as a small model. In 20,000 random programs, no name appeared twice, and every name from the program was kept unless it is reserved. For 150 random programs, Qiskit counted the same as with one register `c`.

### What breaks

Python code that reads `result[0].data.c`. If there is no `c`, that is an `AttributeError`. If a program has a `c` next to other registers, it is worse: `data.c` exists, but holds only a part of the result. `result[0].join_data()` works with the old and the new output, and gives the same counts for both. `qclang run` already uses it.

The pull request for this step therefore also

* changes every Python example in `docs/` to `join_data()`: `runtime/execution-model.md` and `runtime/qiskit.md`,
* corrects the pages that describe `q` and `c`, such as `compiler/code-generation.md` and the bit order in `runtime/ibm-quantum.md`,
* adds this to the changelog, under "Changed":

> **Breaking:** the OpenQASM 3 output has a register for each variable, instead of one `q` and one `c`. In Python, replace `result[0].data.c` with `result[0].join_data()`. The counts are the same as before.

**Done when** every row of the table has a test, all golden files show the names of the program, `script/validate_qasm.py` and the Qiskit tests pass, and `qclang run` prints the same counts as before with every provider. One of the tests has named and unnamed bits in turns.

## Step 3: modules

**Done**, in version 0.5.0. [Modules](../language/modules.md) is the page for users. Five points were open, and are decided since 29 December 2026:

| Point | Decision |
|---|---|
| Which files a program can import | Those in its own folder and below. `..` is allowed as long as the path stays there, and symbolic links may not lead out of it. For `qclang test DIR`, the folder is `DIR`. Since 30 December 2026: with a [`qclang.toml`](rfc-standalone-v1-architecture.md#what-the-manifest-does-today), it is the folder of that file |
| How a call names the module | Only in the short form, `states::ghz3(...)`. `std::states::ghz3(...)` is an error that shows it. `as` also works for `std` |
| Files without `main` | `check` and `test` accept them. `compile` and `run` need a `main` |
| How a path is spelled | With `/`, and with upper and lower case as on disk, on every system |
| The first content of `std` | `states::ghz3` and `gates::ccz`. Everything else in [step 5](#step-5-the-library) is open for contributions |

### Syntax

```rust
import std::states;            // comes with the compiler
import "adders.qc";            // a file, relative to this one
import "lib/adders.qc" as wide;

fn main() -> int {
    qreg q[3] = |000>;
    states::ghz3(q);
    ...
}
```

* Imports stand at the top, before the first `fn`, `struct` or `type`.
* A module is named after its file, without `.qc`. If that is not a valid name, `as` is required.
* `import` and `pub` are only special at the top level, where they were an error before. A variable called `import` keeps working, just as `given` does.
* Promises can use the same names: `expect same as gates::ccz`.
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
* **Helpers stay private.** Other files can only call a function that has `pub` in front: `pub fn bell(...)`. Everything else belongs to its file. Its promises are checked all the same, and a promise can use private functions of its own file.
* **`pub` changes nothing in the file itself.** A program that nobody imports does not need it.
* **A `_` at the beginning of a name has no meaning** for the compiler. On this page, it only marks the second version of a function for the reader.
* **One file is one module.** Two imports can reach the same file by different paths. It is still read once, and its promises are checked once.

### Cycles

Two files cannot import each other, directly or through others. Functions cannot be recursive either, so a cycle never helps, and forbidding it keeps the order of errors clear.

### Errors

All of them use the tag `error[import]`, show the place, and end with exit status 1. Tests in `compiler/tests/modules.rs`, `compiler/tests/cli_modules.rs`, `compiler/tests/project.rs` and `wasm/tests/api.rs` have the texts:

| Situation | Message | Hint |
|---|---|---|
| No such file | cannot find `lib/adder.qc` | the path is relative to `main.qc`. Did you mean `lib/adders.qc`? |
| No such library module | `std` has no module 'state' | did you mean 'states'? |
| No such function | module 'states' has no function 'bel' | did you mean 'bell'? |
| Module not imported | module 'states' is not imported | add `import std::states;` at the top |
| Private function | 'carry' is private to `adders.qc` | write `pub fn carry` there, so that other files can call it |
| Cycle | `a.qc` imports itself: `a.qc` -> `b.qc` -> `a.qc` | move the functions that both need into a third file |
| Same name twice | two modules are called 'adders' | give one of them another name: `import "lib/adders.qc" as ...;` |
| Same file twice | 'adders' is imported twice | remove one of the two imports |
| Long form | `std::states::ghz3` is too long: only the module and the function belong in a call | write `states::ghz3(...)` |
| Import below a function | imports have to stand at the top of the file | move this line above the first `fn`, `struct` or `type` |
| `main` in an imported file | `adders.qc` has a `main` function | only the program itself has a `main`. Move it into a file of its own |
| Absolute path | cannot import an absolute path | use a path relative to this file, so that the program works on other computers |
| Outside the folder | `../secret.qc` is outside the folder of the program | move the file into the folder of `main.qc`, compile a program in a folder above both, or write a `qclang.toml` in that folder |
| Outside the project, if there is a `qclang.toml` | `../../secret.qc` is outside the folder of the project | move the file into the folder of `/work/repetition/qclang.toml` |
| `\` in a path | write `/` between folders, not `\` | `import "lib/adders.qc";` works on every system |
| Upper and lower case | `Lib/adders.qc` is spelled `lib/adders.qc` on disk | write it in the same way: on some systems, upper and lower case are different files |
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
* **`std` is not checked again** on your computer. Its text is part of the compiler program and cannot differ from what CI checked. In a copy of the repository, `qclang test std` runs all of its promises for anyone who wants to see it.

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

This is done.

* `Span` and `SourceLoc` knew a line and a column, but no file. Both needed a file number, and showing an error needed all texts instead of one. This was the largest part.
* A new pass reads the imports, finds the files, detects cycles, and gives every function its full name. The later phases then work as today.
* `Compiler::build(source, ...)` stays, for programs without files.
* `qclang check` accepts a file without `main`. `compile` and `run` still need one.
* The JSON of the WebAssembly interface gets a file name for each place.

**Done when** every row of the error table has a test with its complete text, a program with three files and one shared import compiles on Windows and Linux, `import std::...` works in the CLI, the wheel and the playground without a network, and every program in this repository still gives the same output as before.

## Step 4: qubits that come back (`inout`)

**Implemented** as described here. The language pages have the rules for users: [Affine ownership](../language/affine-ownership.md#10-inout-qubits-come-back) and [Promises](../language/promises.md#the-result).

A gate leaves its qubits with the caller: after `H(q[0]);`, `q` is still whole. A function takes them away. With `inout`, a function works like a gate:

```rust
fn plus(inout q: qubit) {
    H(q);
}

fn main() -> int {
    qreg q[2] = |00>;
    plus(q[0]);              // no mark at the call, as for a gate
    CNOT(q[0], q[1]);        // q is still whole
    ...
}
```

* **`inout` stands before the name of a parameter.** It is only special there, so a variable or a parameter called `inout` keeps working.
* **For `qubit` and `qreg[n]` only**, at first. Structs, tuples and classical types get an error that says so.
* **The argument is a variable**, an element of a register or a field of a struct. `plus(make())` is an error, because nobody could use the qubit afterwards.
* **Nothing moves at the call.** So it also works inside `if (m == 1) { ... }`. Today, a qubit that is given to a function there cannot be used afterwards.
* **Functions without `inout` stay as they are.** They still use up their qubits.

**Why not references as in Rust?** A reference is a value that can be stored and returned, so it needs rules about how long it lives. `inout` belongs to one call and needs none. `&` would also suggest that the function only reads, but gates change their qubits, and in QCLang `&` already means "and".

### The qubit has to survive

When the function ends, every qubit of an `inout` parameter has to be there, on every path and at every `return`. There is no way to put another qubit in its place. The compiler checks the function itself, even if nobody calls it, and the error shows both places:

```text
error[ownership]: `inout` qubit 'q' is measured, so the caller cannot get it back
 --> main.qc:3:20
  |
1 | fn read(inout q: qubit) -> cbit {
  |         -------------- given back when 'read' ends
...
3 |     return measure(q);
  |                    ^
  |
  = hint: measure a helper qubit instead, or remove `inout` if 'read' uses up the qubit
```

| In the function | Message | Hint |
|---|---|---|
| `measure(q)` | `inout` qubit 'q' is measured, so the caller cannot get it back | measure a helper qubit instead, or remove `inout` if 'read' uses up the qubit |
| `measure(q)` in one branch | `inout` qubit 'q' is measured on one path, so the caller cannot get it back | the same |
| `measure(r[1])`, with `inout r: qreg[3]` | `inout` qubit 'r[1]' is measured, so the caller cannot get it back | the same |
| `let b: qubit = q;` | `inout` qubit 'q' is moved, so the caller cannot get it back | use 'q' itself |
| `take(q);`, where `take` has no `inout` | `inout` qubit 'q' is moved into 'take', so the caller cannot get it back | if 'take' gives the qubit back, make its parameter `inout` too |
| `return q;` | `inout` qubit 'q' is returned, but it goes back to the caller anyway | leave 'q' out of the `return` |

### No qubit twice in one call

A call cannot get the same qubit twice if one of the two parameters is `inout`. Here, `foo` takes a qubit and a register, both `inout`:

```text
error[ownership]: qubit 'q[0]' is passed more than once to function 'foo'
 --> main.qc:7:15
  |
7 |     foo(q[0], q);
  |               ^
  |         ---- first passed here
  |
  = hint: an `inout` argument needs qubits of its own, and the register 'q' contains 'q[0]'
```

The same rule for parameters of other types:

| Call | Result |
|---|---|
| `foo(q[0], q[1])` | fine |
| `foo(q[0], q)`, `foo(q, q[0])`, `foo(q, q)` | the error above, in any order |
| `foo(q[i], q)` | the error above, whatever `i` is |
| `foo(q[i], q[j])` | an error if `i` and `j` are the same in some round of the loops. It is found after they are unrolled, as for gates today |
| `foo(a, measure(a))` | an error that shows both places: `a` is in use during the whole call, so it cannot be measured in it |

If neither parameter is `inout`, the error stays "use of moved quantum value", as today.

### Promises

The digits of `given` do not change: one for each qubit and bit of the parameters. **The result is the `inout` parameters, in their order, and then the returned value.**

```rust
// Are the two qubits different? Both stay as they are, if they are not in a superposition.
fn parity(inout a: qubit, inout b: qubit) -> cbit
    given 01 expect 011: 100%        // a, b, and the returned bit
    given 11 expect 110: 100%
    given any expect same as _parity_by_phase
{
    qubit helper = |0>;
    CNOT(a, helper);
    CNOT(b, helper);
    return measure(helper);
}
```

| Function | Digits of the result |
|---|---|
| `fn f(inout a: qubit, inout b: qubit)` | `a`, `b` |
| `fn f(inout a: qubit, inout b: qubit) -> cbit` | `a`, `b`, the returned bit |
| `fn f(inout a: qubit, b: qubit) -> cbit` | `a`, the returned bit. `b` is used up |
| `fn f(inout a: qubit) -> qubit` | `a`, the returned qubit |
| `fn f(inout a: qubit) -> int` | `a`. A number is not a digit, as today |
| `fn f(a: qubit, b: qubit) -> cbit` | the returned bit, as today |
| `fn f(a: qubit, b: qubit)` | `a`, `b`, as today: without a returned qubit or bit, the parameters are the result |

So `parity` means the same as a function that returns `(a, b, measure(helper))`. That form already works, and all other rules follow from it:

* **A returned bit needs percentages.** `expect |011>` is an error, because a measured bit has no state.
* **Percentages do not show phases.** `same as` does, also next to a returned bit: it compares the qubits for each result of the measurement. An extra `Z(a)` in `parity` keeps both percentages and is found by the last promise.
* **`same as input` needs one digit of the result for each digit of the input.** It fits a function whose parameters are all `inout` and that returns no qubit or bit. `parity` has one digit too many.
* **`same as` compares digits, not signatures.** A function with `inout` can be compared with one that returns its qubits.
* **`exactly` does not work with a returned bit**, as today. It works if the function returns nothing or only new qubits.

### Why before the library

Nearly every function in `std` gives its qubits back. If `inout` came later, all of their signatures would change, and so would every program that uses them. Steps 3 and 4 do not depend on each other, so step 4 can also come first.

### Work in the compiler

* The parser reads `inout`, and `Param` in `ast.rs` remembers it.
* `ownership_checker.rs` treats the argument as used and not as moved, and checks it at every end of the function. This is where both new errors come from.
* The builder already pastes the function in with the qubits of the caller. It has to compare the arguments after loops are unrolled.
* `promise.rs` puts the `inout` parameters in front of the returned value.
* The highlighters, and the pages about [ownership](../language/affine-ownership.md), [types](../language/type-system.md), [promises](../language/promises.md) and [semantics](../research/quantum-semantics.md).

**Done when** every row of the three tables has a test, the errors with their complete text, and every program in this repository still gives the same output as before.

## Step 5: the library

### Two tiers

**Tier 1** comes first. Everything in it fits into the limits for promises, so every function is proved for all inputs or for its one meaningful input.

`gates::ccz` and `states::ghz3` [exist](../language/standard-library.md) already.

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

```rust
// carry becomes the sum of the three bits, and out changes if the new carry is 1.
fn full_adder(inout a: qubit, inout b: qubit, inout carry: qubit, inout out: qubit)
    given 0110 expect |0101>
    given 1110 expect |1111>
    given any expect exactly same as _by_majority
{
    CCX(a, b, out);
    CNOT(a, b);
    CCX(b, carry, out);
    CNOT(b, carry);
    CNOT(a, b);
}

// The textbook way: carry out if at least two inputs are 1.
fn _by_majority(inout a: qubit, inout b: qubit, inout carry: qubit, inout out: qubit) {
    CCX(a, b, out);
    CCX(a, carry, out);
    CCX(b, carry, out);
    CNOT(a, carry);
    CNOT(b, carry);
}

// (a, b, 000) -> (a, b, a + b). Uses full_adder on single qubits of a register.
fn add2_into(inout a: qreg[2], inout b: qreg[2], inout sum: qreg[3])
    given 0111000 expect |0111100>        // 1 + 3 = 4
    given 1110000 expect |1110101>        // 3 + 2 = 5
    given 1111000 expect |1111110>        // 3 + 3 = 6
{
    full_adder(a[1], b[1], sum[2], sum[1]);
    full_adder(a[0], b[0], sum[1], sum[0]);
}
```

In `full_adder`, the two single inputs are for the reader. The last promise covers all 16 inputs and every superposition of them, including phases. `add2_into` still needs a promise like that one: with its three single inputs, one of its gates can be left out and nobody notices, because the first carry is always 0. [Rule 4](#rules-for-every-function) finds this.

This compiles, and all of its promises hold. A test in `compiler/tests/inout.rs` checks the block above. In `std`, `full_adder` and `add2_into` will be `pub fn`. The block leaves the word out, because it stands in one file.

To see whether this plan can work, 15 functions of both tiers were written as a test, with returned qubits instead of `inout`: `bell`, `uniform4`, `ghz4`, `w3`, `ccz`, `c3x`, `full_adder`, `increment3`, `add2`, `qft3`, `grover_diffuser3`, `bernstein_vazirani3`, `superdense_coding`, `exp_zz` and a corrected bit-flip code. All 56 promises hold. In the functions for states, arithmetic and algorithms, each of the 80 gates was also left out once, and a promise noticed every time. The bit-flip code did not pass this test: it returned only one of its three qubits, so two of its corrections had no effect on any result. A library version has to return all three.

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
11. **It takes a qubit as `inout`** if the caller keeps it. It returns only what is new: bits, numbers or new qubits.

Points 3 and 4, and parts of 1 and 2, are tests that run for the whole library (`compiler/tests/std_library.rs`), so contributors do not have to write them. For point 7, add a call to `compiler/tests/golden/std_library.qc`.

### Issues for library functions

When steps 3 and 4 are finished, a form `.github/ISSUE_TEMPLATE/library_function.yml` can collect proposals. It is described here and not added yet:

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

## Step 6: what waits, and for what

| Feature | It starts when |
|---|---|
| **Sizes as parameters** `qreg[N]` (LT-1) | three functions exist in three sizes each, or somebody needs a size that is missing. It needs a decision about promises: they can only be checked for sizes that are named |
| **`controlled` and `adjoint`** (LT-2) | `std` has three pairs such as `qft3` and `inverse_qft3` that are kept in step by hand |
| **Register slices** `q[a..b]` | sizes as parameters exist. Without them, a slice saves little. The form is decided: `q[b]` is [not part of it](rfc-standalone-v1-architecture.md#slices) |
| **Own `gate` definitions in the output** | the importer with the fix for issue 70 is on PyPI, and the output of a real program is too long to read |
| **A manifest `qclang.toml`** | modules and `std` work without it, which they do now. [The first part](rfc-standalone-v1-architecture.md#what-the-manifest-does-today) is in version 0.5.0: a name, a version, and the folder of the project as the limit for imports. `main` came in 0.6.0, with `qclang build`. Dependencies wait. This is decided: it is the last part of [the same milestone](rfc-standalone-v1-architecture.md#m2-projects-and-modules-v05). A single file, relative paths and `std` never need one |
| **A registry** | see [Why one repository](#why-one-repository) |

## Open questions

* Should `qclang test std` also work without a copy of the repository?
* `fn f(mut q: qubit)` is accepted today, but `mut` does nothing there. Should it become an error that suggests `inout`?

Comments are welcome in the [discussions](https://github.com/Asmodeus14/qclang/discussions).
