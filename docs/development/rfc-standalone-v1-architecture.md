# RFC: QCLang 1.0 as a standalone language

**Status:** proposal of 29 December 2026. [Three points](#what-this-changes-in-earlier-plans) are decided: `pub`, the slices `q[a..b]`, and `qclang.toml` at the end of M2. The first part of [M2](#m2-projects-and-modules-v05) is in version 0.5.0: imports, `pub fn`, the first functions of `std`, and `qclang.toml` with two keys. Version 0.6.0 adds `qclang new` and `qclang build`. Nothing else on this page works yet, unless it says so. The version numbers are an order, not dates.

QCLang started as a safer way to write circuits for Qiskit, with a playground to show it. This page plans what it should become: a language of its own, whose compiler tells you what it has checked and what it has not. It begins where [modules and the standard library](rfc-stdlib-and-modules.md) end, and it [changes some points](#what-this-changes-in-earlier-plans) of that plan.

## Summary

1. **The check is the product.** Every program gets an answer for every promise: it holds, it is broken, it holds within limits that are printed, or it was not checked. A weaker answer never looks like a stronger one.
2. **Three ways to check** give these answers: [exact simulation](#tier-1-exact-simulation) for small functions, [stabilizers](#tier-2-stabilizers) for large Clifford functions, and [checks with limits](#tier-3-checks-with-limits) for the rest.
3. **The language does not depend on one output.** Its rules live in the compiler's own representation. What Qiskit's importer can or cannot read is a matter of [one output module](#the-language-and-its-outputs).
4. **Four milestones** lead to 1.0: [projects](#m2-projects-and-modules-v05), [abstraction](#m3-abstraction-v06), [checks and run-time control](#m4-checks-run-time-control-and-qir-v07-to-v08), and [tools with a specification](#m5-tools-and-specification-v09-to-v10). Each one has a condition to start, a list of what it leaves out, and a test for being done.

## What QCLang is for

**You write what a function has to do next to the function, and the compiler checks it on every build, before anything runs.** The [bug contest](../../benchmarks/stage3/RESULTS.md) shows what that is worth, and where it ends: QCLang caught 19 of 20 real bugs, all at compile time and with 38 test lines. Guppy and Q# caught all 20, most of them by tests at run time, with 103 and 136 lines. All programs in the contest were small.

| QCLang is | QCLang is not |
|---|---|
| A language with its own rules for qubits, functions and promises | A front end for one framework. Qiskit is one user of the output |
| Usable without Python, an account or a network: compiler, checks and simulator are one program | A cloud service, or a client for one vendor |
| A tool for programs that have to be right | A tool for the largest circuits, or for pulses |

**Vendor-neutral** has to be earned. Today there is one output, OpenQASM 3, and every claim about it was tested with Qiskit. No program has ever run on real hardware through `qclang run`. Two independent outputs, and results from a second toolchain, are part of [M4](#m4-checks-run-time-control-and-qir-v07-to-v08).

### Four rules for every feature

1. **It says what it means for the check.** A feature that no tier can check is still possible, but then the compiler has to say "not checked" for the functions that use it.
2. **It works completely, or it is an error.** This is the rule since [Stage 1](ROADMAP.md#stages), and it stays.
3. **It does not need a particular output.** If one output cannot express it, the error names that output.
4. **It works offline**, and in the playground, unless it needs files or a machine.

## The contract

### What the compiler answers

Today, a promise is kept, broken, not checked or invalid. One answer is missing: "holds, but only for what was tried".

| Answer | Meaning | Build |
|---|---|---|
| **kept** | Holds for everything that the promise talks about. `given any` means all inputs, also entangled ones | passes |
| **kept within limits** (new) | Holds for the sizes or rounds that are printed. Nothing is known about others | passes, and says the limits |
| **not checked** | No method could decide it. The reason is printed | passes with a warning, fails with `--fail-on-unchecked` |
| **broken** | There is an input for which it is wrong. It is shown | fails |
| **invalid** | The promise makes no sense for this function | fails |

Three things never happen:

* The compiler does not turn "not checked" or "kept within limits" into "kept", in a message, an exit status or JSON.
* A check does not sample and then say "kept". Random inputs may find a broken promise faster, but they prove nothing.
* The method is not a secret. Every answer names it, because "kept" is as good as the code that decided it.

**"Exact" is not a formal proof.** The simulation uses 64-bit numbers and accepts differences up to 10⁻⁹. An error in the simulator could hide an error in a program, which is why the tests compare it with a second simulator and with Qiskit. The documentation has to keep saying this.

### Tier 1: exact simulation

This exists. It follows the state through a function, with every measurement result, up to 20 qubits. `given any` and `same as` need twice the qubits of the input and reach [10 input qubits](../language/promises.md#when-a-promise-is-too-large). It covers every gate and every `if`.

It is the reference: another method may say "kept" only where this one would, and the tests compare them wherever both work.

### Tier 2: stabilizers

Circuits of `H S Sdg SX X Y Z CNOT CY CZ SWAP` and measurements, the Clifford circuits, do not need a state with 2ⁿ numbers. A table of about 2n × 2n bits is enough ([Aaronson and Gottesman, 2004](https://arxiv.org/abs/quant-ph/0406196)). [Stim](https://arxiv.org/abs/2103.02202) shows how far that goes. Error correction, teleportation, GHZ states and syndrome measurements live here, and they are the programs that outgrow 20 qubits first.

| Promise | How a table answers it |
|---|---|
| `given any expect same as f` | Both functions send every Pauli operator to the same one. This covers all inputs |
| `given 000 expect \|000> + \|111>` | The state of the table is compared with the terms of the ket |
| `expect 0: 50%, 1: 50%` | A result is either fixed or a fair coin. Any other percentage is broken at once |
| A correction such as `if (r == 1) { X(q); }` | A Pauli gate only changes signs, so the table stores which results a sign depends on ([SymPhase](https://arxiv.org/abs/2311.03906) does this). There are no branches to follow |
| `exactly` | **Not from the table alone.** It forgets the global phase |

A test with Qiskit's `Clifford` class shows the size of the step, and its limit. Two versions of a random function on 300 qubits, with 20,000 and 45,034 gates, were compared in 1.2 seconds, and one additional `Z` was found. But −1 times the identity counts as the identity. `exactly` therefore needs one amplitude in addition, or the answer is "not checked".

One `T`, `CCX` or rotation in the function, and this tier does not apply. Angles such as `RZ(1.5707963267948966, q)` are not read as `S` in the first version, because that needs a rule for rounding.

### Tier 3: checks with limits

Some promises cannot be decided for everything at once:

* **A function for every size**, `qreg[N]`. Every size is a different circuit.
* **A loop that ends when a measurement says so.** It has no largest number of rounds.
* **A large function with `T` gates**, for which neither of the first two tiers works.

For the first two, the compiler checks what it can, and prints the limits:

```text
promise of 'ghz' holds for N = 2 to 8 (exact simulation)
promise of 'until_zero' holds within 20 rounds (exact simulation)
  1 of 1048576 runs takes longer
```

* **Sizes.** The promise names the sizes. In addition, every size that the program uses is checked, if it is small enough. The compiler never says "for all N", because it does not prove that.
* **Rounds.** The promise has to hold for every run that ends within the limit. The share of the runs that need more is printed.
* **Everything else is "not checked"**, as today.

**Unchecked on purpose.** Sometimes the author knows that no method will reach a promise, but it still says what the function is for. Then the source can say so, with a word such as `unchecked`:

```rust
fn repeat_until_success(inout q: qubit)
    unchecked given any expect same as _rotation
```

* The answer is "not checked", never "kept", and the summary counts these promises separately.
* `--fail-on-unchecked` accepts them, because the word stands in the source and a reviewer sees it. A promise that is unchecked by accident still fails.
* The compiler tries anyway. If the promise can be checked, the word is a warning, and if the promise is broken, that is an error as always.

**Research, not a plan:** methods that prove more without a state. None of them is promised here. One becomes a plan when a prototype outside the compiler proves functions of `std` that tiers 1 and 2 cannot, in seconds, and can also show a wrong input for a broken one.

| Candidate | Why it could fit |
|---|---|
| Path sums ([Amy, 2018](https://arxiv.org/abs/1805.06908)) | Made for the equivalence of Clifford+T circuits, with a reduction that often succeeds without a search |
| Satisfiability for functions with only `X CNOT CCX SWAP` | They move basis states around, so `same as` is a question of ordinary logic. It could cover wide adders |
| SMT with real numbers ([symQV, 2022](https://arxiv.org/abs/2212.02267)) | Reads like a promise. The published examples end at 24 qubits, close to what tier 1 does |
| Decision diagrams and ZX-calculus, as in [MQT QCEC](../related-work.md) | Works today for large circuits, but is a C++ library and not a part of the playground |

### Which tier answers

The compiler chooses, and a program cannot ask for a weaker one:

1. If the function has only Clifford operations and is too large for tier 1, tier 2 answers.
2. Otherwise tier 1 answers, if the function is small enough.
3. With several sizes or an open loop, each size or round goes through 1 and 2, and the result is "kept within limits".
4. Otherwise the answer is "not checked", with the reason and, if one gate is the reason, its place: `line 12: T is not a Clifford gate`.

### Answers for programs

CI jobs, editors and automated agents need the same answers without reading English. Today `qclang compile -f json` has two numbers, `kept` and `unchecked`. M4 adds one entry for each promise:

```json
{
  "schema": "qclang.promises/1",
  "compiler_version": "0.7.0",
  "promises": [
    {
      "function": "encode", "file": "main.qc", "line": 4,
      "status": "kept", "method": "stabilizer", "inputs": "all"
    },
    {
      "function": "ghz", "file": "main.qc", "line": 19,
      "status": "kept_within_limits", "method": "simulation",
      "limits": { "N": [2, 3, 4, 5, 6, 7, 8] }
    },
    {
      "function": "adder", "file": "lib/adders.qc", "line": 7,
      "status": "not_checked", "reason": "too_large",
      "qubits": 40, "limit": 20, "marked": false
    }
  ]
}
```

* The schema has its own number. A new field does not change it; a new meaning does.
* `marked` is true for a promise that is `unchecked` on purpose.
* An unknown `status` has to be read as "not checked". The documentation says so, and the schema lists all values.
* `check`, `test` and `compile` write the same entries, and the exit status follows the table above.
* A tool that writes QCLang programs gets the input that breaks a promise, and the place of the error, as fields and not only inside a message.

## The language and its outputs

### Where things stand

```text
today
  text -> tree -> checks -> builder ----------------------> circuit -> OpenQASM 3
                            (evaluates, unrolls,              |
                             pastes functions in)             +-> simulators, -O
```

The circuit, called `qir` in the code, is a flat list of gates and measurements, plus an `if` on one bit. It knows places in the text and names of qubits. It does not know functions, loops or promises, because the builder has already used them up. That was right for one output and one file. It has three costs:

* **The builder does two jobs.** It decides what a program means, and what the output can express. Its errors say "OpenQASM 3 cannot express this" for limits that partly come from Qiskit's importer.
* **Some limits are not real.** Quantum operations in a loop that a measurement controls are an error today. But `while (c[0] == true) { ... }` loads with `qiskit-qasm3-import` 0.6.0 in Qiskit 2.0.0 and 2.6.3, and Qiskit's Aer simulator runs it.
* **Everything is done again for every call.** Promises, `adjoint` and generics need functions as things of their own.

### Two layers

```text
proposed
  text -> tree -> checks -> program IR -> lowering -> circuit IR -+-> OpenQASM 3
                                |                                 +-> QIR
                                |                                 +-> simulation
                                |                                 +-> stabilizers
                                +-> promises, generics, adjoint, editor
```

**The program IR** is the checked program: what the analyzer knows today and throws away. It is not a new language, and not a list of instructions.

| It keeps | For |
|---|---|
| Functions with typed parameters, `inout`, and calls that are not pasted in yet | checks of one function at a time, `adjoint`, `qclang doc` |
| Loops, conditions and sizes as they were written | generics, run-time loops |
| The type of every expression, and what every name refers to | the editor, and a lowering that never guesses |
| The promises of each function | all tiers |
| File, line and column of everything | errors in several files |

**The circuit IR** stays what it is: explicitly ordered, with a number for every qubit and bit, and simple enough to simulate. It also keeps the place in the text and the name of the variable for every qubit and bit. It gets `while`, `reset`, and the name `cir`, because `qir` means something else to everybody else (task [IM-3](NEXT_STEPS.md#2-ir-cleanup)).

There is no third layer, and neither MLIR nor LLVM inside. The reasons are those of the [guiding decisions](ROADMAP.md#guiding-decisions). In addition, the compiler runs in the browser and has to stay a small download.

### What an output can do

Each output says what it supports. The lowering asks, and either rewrites the program in a way that is always right, or stops with an error that names the output:

| | OpenQASM 3 for Qiskit | QIR, Base Profile | QIR, Adaptive Profile | Simulation | Stabilizers |
|---|---|---|---|---|---|
| All gates | Yes | Yes | Yes | Yes | Clifford only |
| `if` on a result | Yes | No | Yes | Yes | Only Pauli corrections |
| `if` on several results | Rewritten as nested `if`s | No | Rewritten too | Yes | Only if it can be written as corrections |
| `while` on a result | Yes, tested with Aer | No | Optional | Up to a limit | Up to a limit |
| `reset` | Loads, not used yet | No | Depends on the machine | Yes | Yes |

The columns for QIR come from version 2.1 of its [specification](https://github.com/qir-alliance/qir-spec), of March 2026. Nothing about them was tested.

### What stays inside the OpenQASM output

These are facts about a file format and its readers. No other part of the compiler may know them:

| Fact | Where it is today | Where it belongs |
|---|---|---|
| A comparison has to be `== true`, not `== 1` | OpenQASM output | stays |
| A single bit has to be `bit[1] r;`, or Qiskit drops it from the counts | OpenQASM output, with [#42](https://github.com/Asmodeus14/qclang/pull/42) | stays |
| Names that OpenQASM, `stdgates.inc` or Qiskit's samplers reserve | the same | stays |
| Conditions with `&&` do not load | builder: "one measured bit" | a rewrite that the output asks for |
| No `def`, no integer variables, no loops with an index | builder pastes and unrolls everything | a step of the lowering that the output asks for. All outputs may use it |
| A `cbit` cannot be copied or set to 1 | builder | the language allows it or not, for its own reasons |
| Custom gates with two parameters load wrongly, reverse slices lose gates | [rules of the other RFC](rfc-stdlib-and-modules.md#rules-for-the-output) | the output, as a comment next to its tests |

If an importer gets better, the change is one line in one module and one test.

### In which order

Each step is a pull request that leaves every output in the repository byte for byte the same:

1. Remove the unused operations and rename `qir` to `cir` (IM-3).
2. Give every place in the program a file. Modules need this anyway.
3. Let the analyzer return a tree with types and resolved names, and let the builder read it. This is the program IR.
4. Describe the abilities of an output as data, and move the limits above out of the builder.
5. One interface for checks: a function and its promise go in, one of the five answers comes out. Exact simulation is the first implementation.

Steps 1 and 2 belong to M2, 3 to M3, and 4 and 5 are the start of M4. None of them is done only because it is tidy: each one comes directly before the feature that needs it.

## Milestones

| | Version | In one sentence | Starts when |
|---|---|---|---|
| M1 | 0.4 | More gates, `inout`, and names in the output | This one comes from [#34](https://github.com/Asmodeus14/qclang/pull/34), [#41](https://github.com/Asmodeus14/qclang/pull/41) and [#42](https://github.com/Asmodeus14/qclang/pull/42) |
| M2 | 0.5 | Programs with several files, a library, and projects | `inout` and named registers are merged |
| M3 | 0.6 | Write something once, for every size | Three functions of the library [exist in three sizes each](rfc-stdlib-and-modules.md#step-6-what-waits-and-for-what) |
| M4 | 0.7, 0.8 | Check large functions, react to measurements, and a second output | The program IR exists, and `std::qec` has a function that tier 1 cannot check |
| M5 | 0.9, 1.0 | An editor, a formatter, documentation, and a specification | No feature that changes the grammar is open |

A milestone is finished when its list is, not at a date. If something in it turns out to be wrong, it moves out, and the page says so.

M2 takes longer than planned here: version 0.6.0 still belongs to it. So M3 and what follows get higher numbers than in this table. The order stays.

### M2: projects and modules (v0.5)

**What is in it**

1. **Imports**. This is done, in version 0.5.0. They work as in [step 3 of the other RFC](rfc-stdlib-and-modules.md#step-3-modules): `import std::states;`, `import "adders.qc";`, and calls such as `states::ghz3(q);`.
2. **`pub fn`** for functions that other files may call. This is done, in version 0.5.0. Everything else is private to its file, also for files of the same project. A `_` at the beginning of a name means nothing to the compiler. This is **decided**, and the other RFC has [the rules](rfc-stdlib-and-modules.md#which-name-means-what).
3. **`std/`** inside the compiler: in the program, in the wheel and in WebAssembly, with [tier 1 of the library](rfc-stdlib-and-modules.md#two-tiers). It is there, with [two functions](../language/standard-library.md) so far.
4. **Output files that do not overwrite each other.** This is done, in version 0.4.0. With several inputs, [the directories below their common one are kept](../cli/commands.md#several-files-in-one-directory): `qclang compile a/x.qc b/x.qc -o out` writes `out/a/x.qasm` and `out/b/x.qasm`. If two inputs would still give the same file, that is an error before anything is written. In 0.3.0, the second output replaced the first one without a message.
5. **`qclang.toml`**, at the end, after 1 to 3 work without it. This is **decided:** a single file, a program that imports its own files, and `std` never need a manifest. The first part is in version 0.5.0: `name`, `version`, and [the folder of the project](#what-the-manifest-does-today). `main` is in version 0.6.0, with [`qclang new` and `qclang build`](#new-and-build).
6. **Four small decisions** about classical code, below.

**The manifest** describes a project, and nothing that the source already says:

```toml
[project]
name = "repetition"
version = "0.1.0"
main = "src/main.qc"

[dependencies]
adders = { path = "../adders" }
codes = { git = "https://example.org/codes.git", rev = "4f1c2ab…" }
```

| Key | State |
|---|---|
| `name` | In 0.5.0, required |
| `version` | In 0.5.0, optional |
| `main` | In 0.6.0. Only `qclang build` needs it |
| `[dependencies]` | Planned, together with `qclang fetch`. Until then an error: "not supported yet" |

#### What the manifest does today

[Projects with several folders](../language/modules.md#projects-with-several-folders) is the page for users. These points were open, and are **decided** since 30 December 2026:

* **The folder of `qclang.toml` is the limit for imports.** `app/main.qc` can import `../lib/parity.qc` if the file lies above both. Without a manifest, the limit stays the folder of the program. In both cases, `..`, links and absolute paths do not lead out.
* **The nearest file counts**, from the folder of the program up to the top of the drive. The folder in which the command runs does not matter, and each program of a command has its own project.
* **Imported files belong to the project of the program.** Another `qclang.toml` next to them is not read.
* **It is checked on every build**, even if the program imports nothing. A mistake in it, an unknown key, a wrong type or a file that cannot be read is an `error[project]` with exit status 1, and stops every program of the project.
* **It has no options for commands**, such as a provider or a number of shots. They only come from the command line.
* **The browser has no projects**, and its program contains no parser for them.

#### `new` and `build`

[`qclang new`](../cli/commands.md#new) and [`qclang build`](../cli/commands.md#build) are in version 0.6.0. These points are **decided** since 1 January 2027:

* **`build` needs `main`.** Without it, there is an error and no guess, because a project can also be only a library.
* **The output is `target/<name>.qasm`.** `target` is no key of the manifest, and `build` does not follow a link there. Otherwise, a project from somebody else could choose which file is replaced.
* **There is no cache.** Every build checks all promises of `main` and of what it imports. An old "kept" for a program that has changed would be the worst mistake.
* **A failed build leaves no output**, also not an older one. The exception is a mistake in the manifest itself, because then the name is not certain.
* **One program has one project.** If there is another `qclang.toml` between the folder of the project and `main`, that is an error.
* **`new` only writes into a new or empty folder**, makes no Git repository, and starts no other program.

#### What is still planned

* `qclang test` checks all files of a project, and `check` and `run` find its `main`. Today they need the name of a file or a folder. A single file still needs no manifest.
* A dependency is used by its name: `import adders::ripple;`. `std` cannot be replaced.
* A git dependency needs a full commit. Branches and tags move, so they are an error. `qclang.lock` stores what was used, with a hash of the content.
* Only `qclang fetch` uses the network. `build` and `test` say what is missing, and never download.
* A dependency is text. There are no build scripts and no plugins, so building a program does not run anybody's code.
* Its promises are checked like your own, because nobody else has done it for this version of the compiler.

**Classical code.** Every program pays for what is unclear here:

| | Decision | Why |
|---|---|---|
| `PI` | A `float` that is always there. A variable called `PI` in the program wins | Programs that define their own keep their meaning |
| `%` | For `int`. The sign is that of the left side, so that `a / b * b + a % b` is `a` whenever `a / b` does not overflow. `% 0` is an error | It fits the division that exists. `(i - 1) % n` can be negative, and as an index that is an error and not a wrong qubit |
| `&&`, `\|\|` **(done)** | For `bool`. The right side is only evaluated if it matters, so `i < n && r == 1` tests one measured bit. [After a measured left side](../language/classical-control-flow.md#-and-), it is evaluated in any case, and cannot measure or change qubits. Two measured bits are an error until M4 | Rewriting is always possible with nested `if`s, but `\|\|` then writes a branch twice |
| `U(θ, φ, λ, q)` **(done)** | Means `P(λ, q); RY(θ, q); P(φ, q);` and is written like that | OpenQASM, `u3` and Qiskit's `u` have [three different global phases](rfc-stdlib-and-modules.md#step-1-core-gates-st-4). With this one there is no doubt, and `exactly` works |

**Not in it:** a registry, versions with ranges such as `^1.2`, `struct`s across files, several programs in one manifest, a way to replace the output of `std`.

**Done when**

- [x] Every row of the [error table](rfc-stdlib-and-modules.md#errors) has a test with its complete text
- [x] In a project, `app/main.qc` imports `../lib/parity.qc`, and nothing outside the folder of `qclang.toml` can be imported
- [ ] A program with three files, a path dependency and a git dependency builds on Windows and Linux without a network after one `qclang fetch`
- [ ] Changing one byte of a fetched dependency is an error
- [ ] `import std::...` works in the program, the wheel and the playground, and all promises of `std` are kept, none "not checked"
- [x] Two inputs never write the same file. A test has the same name in two folders, and one that differs only in upper and lower case
- [ ] `PI`, `%`, `&&`, `||` and `U` are in the reference, the playground colours them, and Qiskit agrees with every use in a gate (done for `&&`, `||` and `U`)
- [ ] All programs of 0.4 give the same output as before

### M3: abstraction (v0.6)

**What is in it**

1. **Sizes as parameters.** Only numbers that are known at compile time, and only for lengths. Each size that is used becomes a function of its own.
2. **[Slices](#slices)**, `q[a..b]`, without `q[b]`. A slice is a loan like `inout`: two that overlap cannot go into one call.
3. **Classical helpers:** arrays as parameters and results, `struct`s across files, and functions without qubits that can be used in sizes and angles.
4. **`adjoint f(...)` and `controlled f(...)`** for functions without measurements that return all their qubits. The compiler writes the circuit, and a wrong use is an error at the call.
5. **Gates of your own:** a function marked as a `gate`, which has an inverse and a controlled form. In the output it is pasted in, until [the importer reads two parameters correctly](rfc-stdlib-and-modules.md#rules-for-the-output).
6. **`std` again**, with `ghz` instead of `ghz3`, `ghz4` and `ghz5`. The old names stay for one version, with a warning.

A sketch of a promise for a size. The syntax is open:

```rust
pub fn ghz[N](inout q: qreg[N])
    for N = 3 given 000 expect |000> + |111>
    for N = 2 to 8 given any expect same as _ghz_as_a_chain
{
    H(q[0]);
    for i in range(1, N) { CNOT(q[0], q[i]); }
}
```

#### Slices

The form is **decided:** `q[a..b]` starts with `q[a]` and ends **before** `q[b]`, so it has `b - a` elements. `q[0..2]` is `q[0]` and `q[1]`.

* **Why without the end:** `range(a, b)` in QCLang leaves out its end, and so does `a..b` in Rust. `q[0..k]` and `q[k..n]` then share no qubit and miss none.
* **Who may expect something else:** OpenQASM includes the end in `q[0:2]`, and so does Q# in `0..2`. OpenQASM has another sign, so nobody has to guess. For Q#, the reference needs a sentence and an example.
* **A slice always goes forwards.** `q[2..0]` is an error, not a register in reverse. Both ends are numbers that the compiler knows, and an end after the register is an error too.
* **No output decides what a slice means.** The lowering replaces a slice by its qubits, in their order, so the circuit IR has no slices. How that order is written is a matter of each output. The OpenQASM output writes every operand on its own, [as today](rfc-stdlib-and-modules.md#rules-for-the-output). If it ever writes `q[2:-1:0]` or another reverse slice, the rule for it stays in that module, because `qiskit-qasm3-import` [loses the gates](rfc-stdlib-and-modules.md#rules-for-the-output) of some of them without a message.
* **The lexer has to learn it.** It reads `0..2` as the number `0.` and a stray dot today.

#### Sizes and phases

**Sizes and promises.** A ket has a fixed number of digits, so it needs one size. `same as` works for a range. The answer is ["kept within limits"](#tier-3-checks-with-limits). If the program calls `ghz` with 12 qubits, `N = 12` is looked at too, and the answer for it is printed separately.

**The phase of `controlled`.** `controlled f` makes a global phase of `f` visible. `RZ` and `P` are the usual example. The compiler knows the phase of every gate, so the circuit is right. But a promise without `exactly` does not cover it, and `controlled` of such a function gets a warning.

**Not in it:** type parameters, traits, functions as values, sizes that a measurement decides, `adjoint` of a measurement, recursion.

**Done when**

- [ ] `std` has no function with a size in its name, and every promise that the old functions had is still checked
- [ ] For every function of `std` without a measurement, `f` followed by `adjoint f` is `exactly same as input`, and `controlled f` agrees with Qiskit's `control()` for every size up to the limit
- [ ] Errors in a generic function show its text and the call with its size
- [ ] Overlapping slices are an error in both orders, and in loops after unrolling
- [ ] `q[0..2]` is `q[0]` and `q[1]`. `q[2..0]` and an end after the register are errors
- [ ] No OpenQASM file contains a slice, and Qiskit agrees with every program that uses one
- [ ] A size that was not checked is visible in the summary and the JSON

### M4: checks, run-time control and QIR (v0.7 to v0.8)

The first version brings the checks, the second one what they are needed for.

**v0.7: checks**

1. **[Tier 2](#tier-2-stabilizers)**, first for states and `same as`, then for measurements and corrections.
2. **[Tier 3](#tier-3-checks-with-limits)** for sizes, with the new answer "kept within limits".
3. **[JSON for every promise](#answers-for-programs)**, with a schema in the repository.
4. **`std::qec`**: the repetition code for any distance, the Steane code, and one round of a surface code.

**v0.8: control and a second output**

1. **Run-time `if`, `while` and `reset`:** conditions with several bits, loops until a measurement succeeds, and classical variables of type `bool` that a measurement changes. In a loop, the ownership rules are those of a branch: what one round takes away, the next one cannot use, unless it was reset.
2. **A runner without Python.** `qclang run --provider local` exists and simulates exactly. It learns run-time loops, runs large Clifford programs with tier 2, and takes a `--seed`.
3. **QIR** as a second output: the Base Profile first, then the Adaptive Profile. It is written as text, so the compiler does not need LLVM.

**QIR starts when** somebody names a machine or a tool that reads QIR and not OpenQASM 3, or a contributor brings it. Until then, everything before it is worth having without it.

**Not in it:** numbers of a run-time type other than `bool` and single bits, noise models, decoders as part of the language, pulses, QIR for a specific vendor.

**Done when**

- [ ] For 10,000 random Clifford functions with up to 10 qubits, tier 2 and tier 1 give the same answer, including broken promises
- [ ] The promises of a surface code with distance 5 (49 qubits) are kept within a few seconds, and leaving out any gate breaks one
- [ ] No test finds a promise that is reported as stronger than it was checked. A test changes the limits and looks at every output
- [ ] A loop until success, checked within its limits, gives the same counts locally and in Aer
- [ ] The QIR of every example is accepted by [PyQIR](https://github.com/qir-alliance/pyqir), and [qir-runner](https://github.com/qir-alliance/qir-runner) gives the same counts as the local runner
- [ ] The same program, compiled to both outputs, runs in two toolchains that share no code

### M5: tools and specification (v0.9 to v1.0)

**What is in it**

1. **A language server** in Rust, with an extension for VS Code: errors while typing, types and promises on hover, "go to definition", renaming. The checks of promises run after a pause, and the editor shows which answers are old.
2. **`qclang fmt`** with one style and no options. The lexer drops comments today, so it has to learn to keep them first.
3. **`qclang doc`**: the public functions of a project, with their comments, their promises and the answers.
4. **A small debugger:** step through a run of the simulator, see the state of up to a few qubits after each line, choose the result of a measurement, and draw the circuit as text. The playground can use the same.
5. **A specification** in `docs/spec/`: the grammar, types, ownership, what a program means, what each answer of a check means, and the tolerance. Every rule has a number and at least one test program. CI fails for a rule without a test.

**What 1.0 promises**

| | |
|---|---|
| A program that 1.0 accepts | is accepted by every 1.x, with the same meaning, the same order of bits and the same results |
| Command line, exit status, JSON schemas, `qclang.toml`, public names in `std` | the same |
| Text of errors, text of the output (names and order of gates), speed, limits of the checks | can change |
| **One exception** | If a promise was not checked and a better compiler finds that it is broken, the build fails. The program was wrong before |
| New words in the language | only with a new `edition` in `qclang.toml`. Files without one keep the first edition |

Until 1.0, a minor version may break programs. The changelog then says "Breaking", and what to change.

**Not in it:** a second implementation, a proof that the compiler is correct, a graphical editor for circuits, plugins for other editors than VS Code (the server works with all that speak the protocol).

**Done when**

- [ ] Someone who did not write the compiler can tell from the specification alone what 20 difficult programs do, and is right
- [ ] `qclang fmt` changes no meaning: the output of every program in the repository is the same before and after, and formatting twice changes nothing
- [ ] An error appears in the editor within half a second in the largest file of `std`
- [ ] Two releases in a row did not break a program in the repository
- [ ] A project outside this repository uses QCLang, and its problems are known

## What this changes in earlier plans

The first three rows are **decided** since 29 December 2026. The [other RFC](rfc-stdlib-and-modules.md) and the [roadmap](ROADMAP.md) say the same now. The other rows are proposals.

| Before | Here | Why |
|---|---|---|
| A name that begins with `_` is private, and there is no `pub` | **Decided:** `pub fn` is public, the rest is [private](rfc-stdlib-and-modules.md#which-name-means-what) | A file shows what others may use, and forgetting the word is noticed at once. Forgetting a `_` is not. No program broke, because there were no modules before |
| `qclang.toml` when a program needs code from another repository | **Decided:** at the end of [M2](#m2-projects-and-modules-v05) | `build` and `test` for a whole project are useful before that. Modules and `std` still come first and work without it |
| Slices `q[0:2]`, without saying where they end | **Decided:** [`q[a..b]`](#slices), without `q[b]` | It is the rule of `range`. In OpenQASM, `0:2` has three elements |
| [One IR](ROADMAP.md#guiding-decisions) | A second layer above it | The first one stays as it was planned. Functions and promises need a place too |
| `qreg<N>` in [LT-1](ROADMAP.md#lt-1-richer-quantum-type-system-phase-b) | `qreg[N]` | It is how a fixed size is written today |
| QIR when a provider requires it (LT-3) | The same condition, in M4 | Unchanged. The milestone does not wait for it |

What stays as decided: [one repository, no registry](rfc-stdlib-and-modules.md#why-one-repository), `std` without a version of its own, calls always with the module in front, no recursion, and the rules for library functions. The optimizer (MT-1) and resource estimates (MT-2) stay on the [roadmap](ROADMAP.md). They fit between any two milestones, and 1.0 does not depend on them.

## Where contributors can start

Good work for one person has a clear input, a clear output, and tests that somebody else has already written or that can be generated.

| Subsystem | In and out | It can start | Size | How we know that it works |
|---|---|---|---|---|
| Colours for VS Code | words of the language → grammar file | now | S | the playground colours the same words |
| Rules and tests for the specification | what the compiler does → numbered rules | now, for everything in 0.4 | S each | every rule has a program |
| **Stabilizer check** | a function and a promise → an answer | after M1. It can be a module of its own until step 5 of the [IR](#in-which-order) | L | random functions, compared with tier 1 |
| **`std` modules** | a function with promises | after modules and `inout` | S each | [the rules for the library](rfc-stdlib-and-modules.md#rules-for-every-function) |
| **QIR output** | circuit IR → text | after step 4 | L | PyQIR and qir-runner |
| **Formatter** | text → text | after the lexer keeps comments | M | same output, and twice is the same as once |
| **Language server** | errors with places → protocol | errors only: after M1. The rest: with the program IR | M, then L | recorded sessions |
| `qclang doc` | program IR → pages | after `pub` | M | the pages of `std` |

These parts are not a good start, because every change touches all of the compiler: ownership and `inout`, the program IR, generics, `adjoint` and `controlled`, and the meaning of promises. Please open a discussion before working on them.

As everywhere in this project, nothing here is reserved for anyone, and a draft pull request is welcome early.

## Risks

* **It is a lot for a small project.** If only half of it gets done, it should be M2, M3 and tier 2. The debugger, `qclang doc` and QIR can be dropped without hurting the rest.
* **Three ways to check are three places for mistakes.** A wrong "kept" is the worst bug this compiler can have. That is why tier 1 stays the reference, and why every new method is compared with it on thousands of random functions before anybody sees its answers.
* **"Kept within limits" could be read as "kept".** The summary always shows it on a line of its own, and `--fail-on-unchecked` gets a stricter sister if CI jobs need one.
* **Run-time loops weaken the main idea.** Every program that uses them loses an unlimited answer. If most programs in `std` ended up there, that would be a reason to stop.
* **Qiskit's importer may change or end.** The second output, and tests that use the simulators of the compiler, are the insurance.

## Open questions

* What should the syntax for sizes in promises be? `for N = 2 to 8 given ...` reads well, but `for` already starts a loop.
* Is "kept within limits" enough for `--fail-on-unchecked`, or does it need a second switch?
* `unchecked` for a promise that nobody can check: a good way to be honest, or an invitation to skip the work?
* May a slice be empty, as `q[1..N]` is for `N = 1`? `range(1, 1)` is allowed and does nothing, but no program can create a register without qubits today.
* Is `gate` a word of its own, or does every function without measurements have an `adjoint` and a `controlled` form?
* Should a dropped qubit always be an error, as in Guppy? Since 0.3.0 it is one [if its gates have no effect](../language/affine-ownership.md). A helper qubit that is dropped while it is still entangled changes the result, and only a promise finds that.

Comments are welcome in the [discussions](https://github.com/Asmodeus14/qclang/discussions).
