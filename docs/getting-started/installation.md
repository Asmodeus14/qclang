# Installation

## From source (recommended)

Requirements: a recent stable Rust toolchain (`rustup`, `cargo`). QCLang 0.2.2 is developed and tested with Rust 1.99.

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

### Linux build dependencies

The `qclang update` command uses `self_update`, which links against OpenSSL on Linux:

```bash
sudo apt-get install -y pkg-config libssl-dev
```

## Prebuilt binaries

Tagged releases on [GitHub Releases](https://github.com/Asmodeus14/qclang/releases) include
`qclang-linux-x86_64.tar.gz` and `qclang-windows-x86_64.zip`, built by
`.github/workflows/release.yaml`. Extract the archive and put the `qclang` binary on your `PATH`.

> Releases are built from tags. A release older than the current source does not include the
> fixes described in [FINAL_REPORT.md](../development/FINAL_REPORT.md).

## Updating

```bash
qclang update            # interactive: choose a release
qclang update --latest   # newest release
qclang update --tag v0.2.1
```

`update` downloads a release binary from GitHub and replaces the running executable. It needs network access and write permission to the install location.

## Optional: Qiskit for validating output

QCLang does not depend on Python. To check generated OpenQASM with an independent parser, see
[Testing → Independent QASM validation](../development/testing.md#independent-qasm-validation).
