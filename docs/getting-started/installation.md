# Installation

To try QCLang without installing anything, use the [playground](https://asmodeus14.github.io/qclang/playground/).

## With pip (recommended)

```bash
pip install qclang
qclang --version          # qclang 0.4.1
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

If you installed QCLang with pip:

```bash
pip install --upgrade qclang
```

If you downloaded it from GitHub Releases:

```bash
qclang update              # choose a release from a list
qclang update --latest     # the newest release
qclang update --tag <TAG>  # this release, even if it is older
```

`update` downloads the program from GitHub and replaces the one that is running. It needs network access and write permission to the install location.

- It shows which file it replaces, and asks. Only `y` or `yes` continues. Enter changes nothing. Scripts need `--yes`, because without an answer nothing changes either.
- It compares the SHA-256 checksum of the download with the one that GitHub lists for the file. If they differ, or if there is none, it installs nothing.
- If your version is newer than every release, as after a build from source, `--latest` changes nothing.
- If pip installed the program, `update` stops with an error, because pip would not know about the new version. Up to version 0.4.0, it replaced the program anyway. If that happened to you, `pip install --force-reinstall --no-deps qclang` repairs it.
  - It recognizes the program by the files that pip has listed. Tools such as pipx and uv can put a copy into another folder, above all on Windows. `update` does not recognize such a copy, so use the same tool to update it.

An installed v0.2.1 can update itself with `qclang update --latest`. It wrote OpenQASM 2.0 and accepted some wrong programs, so read the [changelog](../../CHANGELOG.md) before you compile old programs again.

## More than one `qclang`

Does `qclang --version` show an older version than the one that you installed? Then there are probably two programs, for example one from GitHub and one from pip. The first one on your `PATH` runs. This lists all of them, in that order:

```bash
where.exe qclang      # Windows
which -a qclang       # Linux and macOS
```

- `pip install --upgrade qclang` updates only the program from pip. It does not warn you if another one comes first on your `PATH`.
- `qclang update` replaces only the program that runs.

[Remove](#uninstalling) the one that you do not need, and open a new terminal.

`python -m qclang` does not work, because the package contains no Python module. Use `qclang`.

## Uninstalling

There is no `qclang uninstall`. Remove the program in the way that you installed it:

- **With pip:** run `pip uninstall qclang` in the same environment. Packages that came with `qclang[qiskit]`, such as Qiskit, stay.
- **From GitHub Releases:** find the program with `where.exe qclang` or `which -a qclang`, and delete that file.
  - On Windows, if the folder was only for QCLang, delete it too, and remove it from your `PATH`: search for "environment variables" in the Start menu.
  - On Linux, a program in `/usr/local/bin` needs `sudo rm /usr/local/bin/qclang`.
- **With Cargo:** `cargo uninstall qclang_compiler`.
- **More than one:** remove each of them. `pip uninstall` deletes only the program from pip. At the end, `where.exe qclang` or `which -a qclang` finds nothing.

QCLang has no settings or caches that could stay behind. The files that it wrote for your programs, such as `.qasm`, are yours to keep or delete. If you saved an IBM Quantum account, Qiskit keeps it in `~/.qiskit`.

## Optional: Qiskit for validating output

QCLang does not depend on Python. To check generated OpenQASM with an independent parser, see
[Testing → Independent QASM validation](../development/testing.md#independent-qasm-validation).
