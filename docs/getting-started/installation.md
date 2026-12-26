# Installation

To try QCLang without installing anything, use the [playground](https://asmodeus14.github.io/qclang/).

## From source (recommended)

You need a recent stable [Rust](https://rustup.rs/) toolchain (`rustup`, `cargo`). CI tests the newest stable version. On Linux, Rust also needs a C compiler, for example from the package `build-essential`.

```bash
git clone https://github.com/Asmodeus14/qclang.git
cd qclang
cargo install --path compiler
qclang --version          # qclang 0.2.2
```

The repository has **no Cargo workspace at the root**. The compiler crate lives in `compiler/`, so either pass `--path compiler` or `cd compiler` first.

To build without installing:

```bash
cd compiler
cargo build --release
./target/release/qclang --help        # target\release\qclang.exe on Windows
```

## With pip (not available yet)

> **`pip install qclang` does not work yet.** The package will be on PyPI with the next release. Until then, build from source.

```bash
pip install qclang             # from the next release on
```

The package contains the same `qclang` program and no Python code. It needs Python 3.8 or newer and works on Windows and Linux with x86-64. On other systems, build from source.

With Rust installed, pip can already build the newest source:

```bash
pip install git+https://github.com/Asmodeus14/qclang
```

## Prebuilt binaries

> **Do not use v0.2.1**, the latest release. It writes OpenQASM 2.0, does not know promises and accepts
> programs that the current compiler rejects. Build from source until the next release.

Tagged releases on [GitHub Releases](https://github.com/Asmodeus14/qclang/releases) include
`qclang-linux-x86_64.tar.gz` and `qclang-windows-x86_64.zip`, built by
`.github/workflows/release.yaml`. Extract the archive and put the `qclang` binary on your `PATH`.

## Updating

If you installed QCLang with pip, use `pip install --upgrade qclang`. `qclang update` would replace the program without telling pip. Otherwise:

```bash
qclang update              # choose a release from a list
qclang update --latest     # the newest release
qclang update --tag <TAG>  # this release, even if it is older
```

`update` downloads a release binary from GitHub and replaces the running executable. It needs network access and write permission to the install location. If your version is newer than every release, as after a build from source, `--latest` changes nothing.

## Optional: Qiskit for validating output

QCLang does not depend on Python. To check generated OpenQASM with an independent parser, see
[Testing → Independent QASM validation](../development/testing.md#independent-qasm-validation).
