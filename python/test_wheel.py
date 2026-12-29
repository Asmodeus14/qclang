"""Installs a wheel in a new virtual environment and tests the `qclang` in it.

    python python/test_wheel.py dist/qclang-*.whl --native compiler/target/debug/qclang

With `--native`, every command also has to behave exactly like that program: the same text, the
same files and the same exit status. Needs no network and no packages.
"""
import argparse
import glob
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import venv

ROOT = pathlib.Path(__file__).resolve().parent.parent
WINDOWS = os.name == "nt"

# Arguments, and the exit status. They run in a folder with bell.qc, and broken.qc from the README.
COMMANDS = [
    (["--version"], 0),
    (["--help"], 0),
    (["info"], 0),
    (["capabilities"], 0),
    (["check", "bell.qc"], 0),
    (["check", "broken.qc"], 1),
    (["check", "missing.qc"], 1),
    (["check", "--nonsense"], 2),
    (["compile", "bell.qc", "--show"], 0),
    (["compile", "bell.qc", "-O", "-f", "json", "-o", "out"], 0),
    (["compile", "broken.qc"], 1),
] + [([name, "--help"], 0) for name in ("check", "compile", "run", "test", "update")]

# These hold their expected output or their expected error.
SAMPLES = ["tests", "tests/stage2", "examples", "examples/modules", "examples/invalid", "compiler/tests/golden", "compiler/tests/ui/fail"]


def run(program, args, folder):
    env = {k: v for k, v in os.environ.items() if k not in ("CLICOLOR_FORCE", "PYTHONPATH")}
    return subprocess.run([str(program), *args], cwd=folder, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=300)


def try_all(program, folder):
    """The exit status, the output and the written files of every command."""
    folder.mkdir()
    shutil.copy(ROOT / "examples" / "bell.qc", folder)
    readme = (ROOT / "python" / "README.md").read_text(encoding="utf-8")
    (folder / "broken.qc").write_text(re.search(r"```rust\n(.*?)```", readme, re.S).group(1), encoding="utf-8")
    results = []
    for args, status in COMMANDS:
        r = run(program, args, folder)
        # The time that a build takes is different every time.
        text = [re.sub(rb"in \d+\.\d+s", b"in _s", out) for out in (r.stdout, r.stderr)]
        assert r.returncode == status, f"qclang {' '.join(args)}: exit status {r.returncode}, not {status}\n{r.stderr.decode()}"
        results.append((args, r.returncode, *text))
    files = {p.relative_to(folder).as_posix(): p.read_bytes() for p in sorted(folder.rglob("*")) if p.is_file()}
    return results, files


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("wheel")
    parser.add_argument("--native", type=pathlib.Path)
    options = parser.parse_args()
    wheels = glob.glob(options.wheel)
    assert len(wheels) == 1, f"expected one wheel, found {wheels}"
    wheel = pathlib.Path(wheels[0]).resolve()
    version = wheel.name.split("-")[1]

    with tempfile.TemporaryDirectory() as temp:
        temp = pathlib.Path(temp).resolve()
        venv.create(temp / "venv", with_pip=True)
        scripts = temp / "venv" / ("Scripts" if WINDOWS else "bin")
        python, program = (scripts / (name + (".exe" if WINDOWS else "")) for name in ("python", "qclang"))
        assert not program.exists()
        subprocess.run([python, "-m", "pip", "install", "--quiet", "--disable-pip-version-check", "--no-index", wheel], check=True)

        results, files = try_all(program, temp / "wheel")
        assert results[0][2].decode().strip() == f"qclang {version}", results[0]
        assert files["bell.qasm"].splitlines() == (ROOT / "examples" / "bell.qasm").read_bytes().splitlines()
        assert b"'bell' does not do what it promises" in results[5][3], results[5]
        print(f"{wheel.name}, {wheel.stat().st_size / 1e6:.2f} MB, program {program.stat().st_size / 1e6:.2f} MB")
        print(f"{len(results)} commands: right exit status")

        if options.native:
            native_results, native_files = try_all(options.native.resolve(), temp / "native")
            for ours, theirs in zip(results, native_results):
                assert ours == theirs, f"different from {options.native}:\n{ours}\n{theirs}"
            assert files == native_files
            print(f"{len(results)} commands and {len(files)} files: same as {options.native}")

        for folder in SAMPLES:
            r = run(program, ["test", folder], ROOT)
            assert r.returncode == 0, r.stdout.decode()
            print(f"qclang test {folder}: {r.stdout.decode().strip().splitlines()[-1]}")

        subprocess.run([python, "-m", "pip", "uninstall", "--quiet", "--yes", "qclang"], check=True)
        assert not program.exists()


if __name__ == "__main__":
    sys.exit(main())
