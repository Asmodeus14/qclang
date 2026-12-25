#!/usr/bin/env python3
"""Stage 1 score: 16 feature tests, 6 unsafe programs and every repo sample.

    pip install -r tests/stage1/requirements.txt
    cargo build --manifest-path compiler/Cargo.toml
    python tests/stage1/run.py

The exit status is 0 only when everything passes. See README.md in this folder
for what each kind of test requires.
"""
import argparse
import os
import pathlib
import re
import subprocess
import sys
import tempfile

from qiskit import qasm3

import exact
from expected import CIRCUITS

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FEATURES = sorted((HERE / "features").glob("*.qc"))
UNSAFE = sorted((HERE / "unsafe").glob("*.qc"))
SAMPLES = sorted((ROOT / "tests").glob("*.qc")) + sorted((ROOT / "examples").glob("*.qc"))


class Failure(Exception):
    """A test did not pass; the message says why."""


class Compiler:
    def __init__(self, exe, out):
        self.exe, self.out = exe, out

    def run(self, *args):
        try:
            done = subprocess.run([self.exe, *map(str, args), "--color=never"], capture_output=True, timeout=30)
        except subprocess.TimeoutExpired:
            raise Failure("the compiler did not finish within 30 seconds") from None
        return done.returncode, (done.stdout + done.stderr).decode("utf-8", "replace")

    def compile(self, source):
        """Return (exit status, messages, OpenQASM text or None)."""
        folder = self.out / source.parent.name / source.stem
        status, text = self.run("compile", source, "-o", folder)
        output = folder / f"{source.stem}.qasm"
        return status, text, output.read_text(encoding="utf-8") if output.exists() else None

    def check(self, source):
        return self.run("check", source)[0]


def errors_in(text):
    """Every error as "message (line N)"."""
    found = re.findall(r"^error\[\w+\]: (.*)\n(?: *--> .*:(\d+):\d+$)?", text, re.M)
    return [f"{message} (line {line or 'unknown'})" for message, line in found]


def compiled(compiler, source):
    """Compile a valid program and read the output back with Qiskit."""
    status, text, qasm = compiler.compile(source)
    if status != 0:
        raise Failure("does not compile: " + (errors_in(text) or [f"exit status {status}"])[0])
    if qasm is None:
        raise Failure("compile reported success but wrote no .qasm file")
    try:
        return qasm3.loads(qasm)
    except Exception as exc:  # any importer error means the output is not usable
        raise Failure(f"Qiskit cannot read the output: {exc}") from exc


def gives_right_answer(compiler, source):
    got, want = compiled(compiler, source), CIRCUITS[source.stem]()
    sizes = [(c.num_qubits, c.num_clbits) for c in (got, want)]
    if sizes[0] != sizes[1]:
        raise Failure("has {} qubits and {} bits, expected {} and {}".format(*sizes[0], *sizes[1]))
    got, want = exact.results(got), exact.results(want)
    if not exact.same(got, want):
        show = lambda r: ", ".join(f"{''.join(map(str, k)) or '-'}: {p:.4f}" for k, p in exact.probabilities(r).items())
        raise Failure(f"wrong result: outcomes {{{show(got)}}}, expected {{{show(want)}}} (or the same odds with a different state)")


def is_rejected(compiler, source):
    """The program must fail for the stated reason, at the marked line."""
    lines = source.read_text(encoding="utf-8").splitlines()
    reason = lines[0].removeprefix("// expect-error:").strip()
    marked = [n for n, line in enumerate(lines, 1) if line.endswith("// error-line")]
    status, text, qasm = compiler.compile(source)
    if status == 0:
        raise Failure("was accepted")
    if status != 1:
        raise Failure(f"the compiler crashed (exit status {status})")
    if qasm is not None:
        raise Failure("was rejected but still wrote a .qasm file")
    errors = errors_in(text)
    for error in errors:
        at = re.search(r"\(line (\d+)\)$", error)
        # The compiler prints messages without a capital letter.
        if reason.lower() in error.lower() and at and (not marked or int(at[1]) in marked):
            return
    where = f" at line {marked[0]}" if marked else " with a line number"
    raise Failure(f"expected an error containing '{reason}'{where}, got: {(errors or ['no message'])[0]}")


def check_agrees_with_compile(compiler, source):
    is_rejected(compiler, source)
    wrong = []
    for program in FEATURES + UNSAFE + SAMPLES:
        if (compiler.check(program) == 0) != (compiler.compile(program)[0] == 0):
            wrong.append(program.stem)
    if wrong:
        raise Failure(f"`check` and `compile` disagree on {len(wrong)} programs: {', '.join(wrong)}")


def feature_test(source):
    if source.stem == "check_exit_code":
        return check_agrees_with_compile
    return gives_right_answer if source.stem in CIRCUITS else is_rejected


def main():
    parser = argparse.ArgumentParser(description="Run the Stage 1 tests and print the score.")
    default = ROOT / "compiler" / "target" / "debug" / ("qclang.exe" if os.name == "nt" else "qclang")
    parser.add_argument("--qclang", type=pathlib.Path, default=default, help="compiler to test")
    args = parser.parse_args()
    sys.stdout.reconfigure(errors="replace")  # compiler messages may not fit the console encoding
    if not args.qclang.exists():
        sys.exit(f"{args.qclang} not found; build it with: cargo build --manifest-path compiler/Cargo.toml")
    if (len(FEATURES), len(UNSAFE)) != (16, 6):
        sys.exit(f"expected 16 feature tests and 6 unsafe programs, found {len(FEATURES)} and {len(UNSAFE)}")

    groups = [
        ("Feature tests passing", FEATURES, feature_test),
        ("Unsafe programs blocked", UNSAFE, lambda _: is_rejected),
        ("Repo samples compiling", SAMPLES, lambda _: compiled),
    ]
    summary, complete = [], True
    with tempfile.TemporaryDirectory() as tmp:
        compiler = Compiler(args.qclang.resolve(), pathlib.Path(tmp))
        for title, programs, test_for in groups:
            print(f"\n{title}")
            passed = 0
            for source in programs:
                try:
                    test_for(source)(compiler, source)
                    passed += 1
                    print(f"  PASS  {source.stem}")
                except Failure as failure:
                    print(f"  FAIL  {source.stem}: {failure}")
            complete &= passed == len(programs)
            summary.append(f"{title}: {passed}/{len(programs)}")
    print("\nStage 1 score\n  " + "\n  ".join(summary))
    if "GITHUB_STEP_SUMMARY" in os.environ:
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as page:
            page.write("## Stage 1 score\n\n" + "".join(f"- {line}\n" for line in summary))
    return 0 if complete else 1


if __name__ == "__main__":
    sys.exit(main())
