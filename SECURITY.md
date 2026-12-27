# Security

## Reporting a problem

Please report security problems **privately**: [open a private report on GitHub](https://github.com/Asmodeus14/qclang/security/advisories/new). Only you and the maintainers can see it. Do not open a public issue.

Tell us what happens, how to repeat it, and which version you use (`qclang --version`), or that it was in the playground.

## What counts

* A `.qc` file that makes `qclang` write outside its output folder, run a program or read something it should not.
* A playground link or program that runs code in the page or reaches other data in the browser.
* A problem in `qclang update`, which replaces the program with a download.
* An IBM Quantum key that ends up in the output, in a file or in a log.

A wrong circuit, a crash or a missing error is a normal bug, even a serious one. Please [open an issue](https://github.com/Asmodeus14/qclang/issues/new/choose) for it.

## Supported versions

Fixes go into `master`, the [playground](https://asmodeus14.github.io/qclang/playground/) and the next release. Older releases get no fixes.
