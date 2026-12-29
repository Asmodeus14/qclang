# Installation

To try QCLang without installing anything, use the [playground](https://asmodeus14.github.io/qclang/playground/).

## With pip (recommended)

```bash
pip install qclang
qclang --version          # qclang 0.4.0
```

[The package](https://pypi.org/project/qclang/) contains the `qclang` program and no Python code. It needs Python 3.8 or newer and works on Windows and Linux with x86-64. On other systems, build from source.

Newer Linux systems can answer `externally-managed-environment`. Then install it in a [virtual environment](https://docs.python.org/3/library/venv.html).

## Download from GitHub Releases

The [latest release](https://github.com/Asmodeus14/qclang/releases/latest) has the same program as a single file. It does not need Python.

- **Windows (x86-64):** extract `qclang.exe` from `qclang-windows-x86_64.zip` into a folder that is on your `PATH`.
- **Linux (x86-64):** the program needs glibc 2.34 or newer, as in Ubuntu 22.04. On older systems, use pip.

  ```bash
  tar -xzf qclang-linux-x86_64.tar.gz
  sudo mv qclang /usr/local/bin/
  ```

## From source

You need a recent stable [Rust](https://rustup.rs/) toolchain (`rustup`, `cargo`). CI tests the newest stable version. On Linux, Rust also needs a C compiler, for example from the package `build-essential`.

```bash
git clone https://github.com/Asmodeus14/qclang.git
cd qclang
cargo install --path compiler
```

The repository has **no Cargo workspace at the root**. The compiler crate lives in `compiler/`, so either pass `--path compiler` or `cd compiler` first.

To build without installing:

```bash
cd compiler
cargo build --release
./target/release/qclang --help        # target\release\qclang.exe on Windows
```

With Rust installed, pip can also build the newest code:

```bash
pip install git+https://github.com/Asmodeus14/qclang
```

## Updating

If you installed QCLang with pip, use `pip install --upgrade qclang`. `qclang update` would replace the program without telling pip. Otherwise:

```bash
qclang update              # choose a release from a list
qclang update --latest     # the newest release
qclang update --tag <TAG>  # this release, even if it is older
```

`update` downloads a release binary from GitHub and replaces the running executable. It needs network access and write permission to the install location. If your version is newer than every release, as after a build from source, `--latest` changes nothing.

An installed v0.2.1 can update itself with `qclang update --latest`. It wrote OpenQASM 2.0 and accepted some wrong programs, so read the [changelog](../../CHANGELOG.md) before you compile old programs again.

## Optional: Qiskit for validating output

QCLang does not depend on Python. To check generated OpenQASM with an independent parser, see
[Testing → Independent QASM validation](../development/testing.md#independent-qasm-validation).
