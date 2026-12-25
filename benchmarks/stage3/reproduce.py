"""Reproduces all 20 runs with one command and compares them with the published results.

    python benchmarks/stage3/reproduce.py [--jobs N]

It needs Git, Rust and Python 3.12 or newer. Everything it makes goes into
`benchmarks/stage3/.reproduce/`, which can be deleted afterwards:

1. The contest compiler is built from commit e05a93f, whatever is checked out now.
2. Guppy, Q# and their packages are installed in the versions of `requirements-lock.txt`.
3. `run.py` runs the fixed and the buggy version of every bug in all three languages.
4. The outcome and the test lines of every bug are compared with `results/results.json`.

The exit code is 0 only if everything is the same.
"""
import argparse
import json
import os
import pathlib
import subprocess
import sys
import venv

SCRIPTS = pathlib.Path(__file__).resolve().parent
REPOSITORY = SCRIPTS.parents[1]
WORK = SCRIPTS / ".reproduce"
CONTEST_COMMIT = "e05a93f"
WINDOWS = sys.platform == "win32"


def run(*command, **options):
    done = subprocess.run([str(part) for part in command], **options)
    if done.returncode:
        sys.exit(f"This step failed: {' '.join(str(part) for part in command)}")


def get_source():
    """A separate clone, so that the checked-out files are not touched."""
    source = WORK / "source"
    if not (source / ".git").exists():
        run("git", "clone", "--quiet", "--no-checkout", REPOSITORY, source)
    run("git", "-C", source, "checkout", "--quiet", "--detach", CONTEST_COMMIT)
    return source / "compiler"


def install_packages():
    folder = WORK / "venv"
    python = folder / ("Scripts/python.exe" if WINDOWS else "bin/python")
    if not python.exists():
        venv.create(folder, with_pip=True)
    run(python, "-m", "pip", "install", "--quiet", "--disable-pip-version-check",
        "-r", SCRIPTS / "requirements-lock.txt")
    return python


def differences(published, new):
    for name, version in published["versions"].items():
        if new["versions"].get(name) != version:
            yield f"{name}: {new['versions'].get(name)} instead of {version}"
    for bug, row in published["bugs"].items():
        for language, old in row.items():
            for key in ("caught", "test_lines"):
                value = new["bugs"][bug][language][key]
                if value != old[key]:
                    yield f"{bug} {language}, {key}: {value} instead of {old[key]}"


def main():
    parser = argparse.ArgumentParser(description="Reproduces all 20 runs of the contest.")
    parser.add_argument("--jobs", type=int, default=min(8, os.cpu_count() or 1))
    args = parser.parse_args()
    if sys.version_info < (3, 12):
        sys.exit("Guppy needs Python 3.12 or newer")
    WORK.mkdir(exist_ok=True)

    print(f"1/3  Building the QCLang compiler of {CONTEST_COMMIT}", flush=True)
    compiler = get_source()
    target = compiler / "target"
    run("cargo", "build", "--release", "--locked", "--quiet", cwd=compiler,
        env=os.environ | {"CARGO_TARGET_DIR": str(target)})

    print("2/3  Installing Guppy and Q#", flush=True)
    python = install_packages()

    print("3/3  Running 20 bugs in 3 languages, which takes 5 to 10 minutes\n", flush=True)
    results = WORK / "results"
    run(python, SCRIPTS / "run.py", "--qclang", target / "release" / ("qclang.exe" if WINDOWS else "qclang"),
        "--jobs", args.jobs, "--output", results, env=os.environ | {"PYTHONUTF8": "1"})

    published, new = (
        json.loads((folder / "results.json").read_text(encoding="utf-8")) for folder in (SCRIPTS / "results", results)
    )
    different = list(differences(published, new))
    print("\nDifferent from the published results:" if different else "\nThe same as the published results.")
    for line in different:
        print(f"  {line}")
    sys.exit(bool(different))


if __name__ == "__main__":
    main()
