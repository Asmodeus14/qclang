# Modules

A program can have several files, and use the functions of the [library `std`](standard-library.md) that comes with the compiler.

Everything on this page needs version 0.5.0 or newer.

```rust
import std::states;                  // a module of the library
import "lib/parity.qc";              // a file, relative to this one
import "lib/count-ones.qc" as count; // the same, with another name

fn main() -> int {
    qreg q[3] = |000>;
    states::ghz3(q);
    ...
}
```

[`examples/modules/`](../../examples/modules/main.qc) is a complete program with three files.

## Imports

* Imports stand at the top of a file, before the first `fn`, `struct` or `type`.
* A file is one module, with the name of the file: `lib/parity.qc` is `parity`. If the name of the file is not a [valid name](syntax.md#lexical-elements), `as` is required.
* A function of a module is always called with the module in front: `states::ghz3(q);`. There is no way to import a name without its module, so a new function in `std` can never change what an old program means.
* The short form is the only one. `std::states::ghz3(q)` is an error that shows the right call.
* `as` gives a module another name, for files and for `std`. Two modules in one file cannot have the same name. If you have a `lib/states.qc` of your own:

```rust
import std::states as library;
import "lib/states.qc";
```

* An import counts only for the file that it stands in. If `a.qc` imports `b.qc`, a program that imports only `a.qc` cannot call `b::f`.
* Only functions can be imported. A function whose parameters or result use a `struct` or `type` of its own file cannot be called from another file.

`import`, `pub` and `as` are only special in these places. A variable or a function can still be called `import`.

## `pub fn`

Other files can only call functions with `pub` in front:

```rust
// lib/parity.qc
pub fn flip_if_odd(inout q: qreg[3], inout target: qubit) { ... }

fn helper(inout q: qubit) { ... }    // only for this file
```

Calling `helper` from another file is an error:

```text
error[import]: 'helper' is private to `lib/parity.qc`
 --> main.qc:6:5
  |
6 |     parity::helper(q[0]);
  |     ^^^^^^^^^^^^^^
  |
 ::: lib/parity.qc:4:1
  |
4 | fn helper(inout q: qubit) {
  | ------------------------- without `pub`
  |
  = hint: write `pub fn helper` there, so that other files can call it
```

Inside its own file, `pub` changes nothing. A program that nobody imports does not need it.

Everything else works across files as it does inside one: [ownership](affine-ownership.md), `inout`, [promises](promises.md), and `same as` with a function of another module, such as `expect same as gates::ccz`. [A function with the name of a gate](quantum-operations.md#functions-with-the-name-of-a-gate) replaces that gate only in its own file.

## Which files can be imported

A program can import the files in its own folder and in the folders below. That folder is the one of the file that you compile. For [`qclang test DIR`](../cli/commands.md#test), it is `DIR`. A [`qclang.toml`](#projects-with-several-folders) makes it a folder further up.

* **`/` between folders, on every system.** `\` is an error.
* **`..` is allowed inside the folder**, as in `import "../parity.qc";` in `lib/more/count.qc`. A path that leaves the folder is an error. So is a symbolic link that leads out of it, an absolute path or an address.
* **Upper and lower case have to be as on disk.** Windows and macOS would accept `Lib/Parity.qc` for `lib/parity.qc`, but Linux would not.
* The file has to end in `.qc` and be UTF-8 text.

If `lib/count.qc` imports `../shared.qc`, `qclang check lib/count.qc` is an error, because `lib/` is then the folder of the program. The same file works when a program above it is compiled, or with a [`qclang.toml`](#projects-with-several-folders) above both.

Two files cannot import each other, also not through others:

```text
error[import]: `a.qc` imports itself: `a.qc` -> `b.qc` -> `a.qc`
```

Two files may import the same third file, by different paths too. It is read once, and its promises are checked once. At most 200 files can import each other in a row.

## Projects with several folders

A program can only use a folder next to its own if both belong to the same project:

```text
repetition/
  qclang.toml
  app/main.qc        import "../lib/parity.qc";
  lib/parity.qc
```

The folder with `qclang.toml` is the folder of the project. Every program in it can import every file in it, also with `..`. All other rules stay as they are above: what lies outside this folder cannot be imported, neither with `..`, nor with a link, nor as an absolute path.

```toml
[project]
name = "repetition"
version = "0.1.0"
main = "app/main.qc"
```

| Key | Needed | Rule |
|---|---|---|
| `name` | yes | letters from a to z, digits, `-` and `_`, starting with a letter. Capital letters are fine. `std` is taken |
| `version` | no | three numbers without zeros in front of them, such as `0.1.0` or `1.12.3` |
| `main` | for `qclang build` | the program of the project, as a path from the folder of `qclang.toml`. It has `/` between folders, no `.` or `..`, and ends in `.qc` |

There are two commands for projects: [`qclang new`](../cli/commands.md#new) makes one, and [`qclang build`](../cli/commands.md#build) compiles its `main`. These commands and the key `main` are on `master`, and not in version 0.5.1 yet, where `main` is an error. A project without `main` is fine for all other commands.

You do not need this file for a single program, for `std`, or for imports from the folder of the program and below.

**There is nothing else in it.** An unknown key is an error, so that a typing mistake is noticed. So is `[dependencies]`: it is [planned](../development/rfc-standalone-v1-architecture.md#m2-projects-and-modules-v05) together with `qclang fetch`, and would do nothing today. The file cannot run commands, and it has no options such as a provider or a number of shots. Those only come from the command line, so a project from somebody else cannot choose them for you.

**Which file counts**

* The search starts in the folder of the program and goes up to the top of the drive. The nearest `qclang.toml` counts. For a program that you name, the folder in which you run `qclang` does not matter. A folder that you are not allowed to look into ends the search.
* Only `qclang build` starts in the folder in which you run it, because it names no program.
* Each program has its own project, also if one command names several programs. `qclang test DIR` still tests only the files directly in `DIR`.
* An imported file belongs to the project of the program that imports it. If there is another `qclang.toml` next to that file, it is not read.
* The name is written in lower case. Windows would also find `QCLang.toml`, but Linux would not, so it is an error.
* It is a UTF-8 text of at most 1 MiB. A link that leads out of its folder is an error.

**A mistake in it stops every program of the project**, even a program that imports nothing. The message shows the full path, because the file can be far above the program:

```text
error[project]: unknown key `nmae`
 --> /work/repetition/qclang.toml:2:1
  |
2 | nmae = "repetition"
  | ^^^^
  |
  = hint: did you mean `name`?

error: could not compile `app/main.qc` due to 1 error in `/work/repetition/qclang.toml`
```

## Files without `main`

An imported file must not have a `main`. [`qclang check`](../cli/commands.md#check) and [`qclang test`](../cli/commands.md#test) accept such a file, and check its types, ownership and promises. `compile` and `run` need a `main`, because its circuit is the output.

## Promises

The promises of all your files are checked on every build, like those of the program itself. `std` is not checked again on your computer: it is part of the compiler, and its promises are checked on every change to it.

## In the playground

The [playground](https://asmodeus14.github.io/qclang/playground/) has only one file, so importing another file is an error there. `import std::...` works.

## Not available

Names without a module in front, imports of `struct` and `type`, passing on an import to others, and packages from other projects. The [RFC](../development/rfc-stdlib-and-modules.md) and the [plan for 1.0](../development/rfc-standalone-v1-architecture.md#m2-projects-and-modules-v05) say what is planned.
