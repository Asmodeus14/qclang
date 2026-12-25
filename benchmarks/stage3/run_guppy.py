"""Runs one Guppy file: the compiler, then the program, then its tests with pytest.

    python run_guppy.py FILE [--repeat N] [--without-test] [--shots N] [--qubits N]

Prints one line of JSON. `run.py` and `check_programs.py` call this script.
"""
import argparse
import contextlib
import io
import json
import pathlib
import runpy
import sys
import tempfile
import traceback

import pytest

import count_lines


def describe():
    """The error as Guppy or Python would print it."""
    text = io.StringIO()
    with contextlib.redirect_stderr(text):
        sys.excepthook(*sys.exc_info())
    return text.getvalue().strip() or traceback.format_exc().strip()


class Collector:
    """Notes how often each test passed, and what pytest says about the first failure."""

    def __init__(self):
        self.tests, self.message = {}, ""

    def pytest_runtest_logreport(self, report):
        if report.when == "call":
            passed, runs = self.tests.get(report.head_line, (0, 0))
            self.tests[report.head_line] = [passed + report.passed, runs + 1]
            if report.failed and not self.message:
                self.message = report.longreprtext

    def pytest_collectreport(self, report):
        if report.failed:
            raise RuntimeError(report.longreprtext)


def run(path, repeat, shots, qubits):
    result = {"stage": None, "message": "", "tests": {}, "counts": {}}
    try:
        module = runpy.run_path(str(path))
        module["main"].check()
    except Exception:
        return result | {"stage": "compile", "message": describe()}
    try:
        outcome = module["main"].emulator(qubits).with_shots(shots).run()
        result["counts"] = {bits: n for bits, n in outcome.register_counts().get("c", {}).items()}
    except Exception:
        return result | {"stage": "run", "message": describe()}
    if any(name.startswith("test_") for name in module):
        seen = Collector()
        for _ in range(repeat):
            with contextlib.redirect_stdout(io.StringIO()):
                pytest.main([str(path), "-q", "-p", "no:cacheprovider"], plugins=[seen])
        result["tests"] = seen.tests
        if seen.message:
            result |= {"stage": "test", "message": seen.message}
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("file", type=pathlib.Path)
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--shots", type=int, default=1)
    parser.add_argument("--qubits", type=int, default=13)  # enough for the largest program
    parser.add_argument("--without-test", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        path = args.file
        if args.without_test:
            path = pathlib.Path(folder) / args.file.name
            path.write_text(count_lines.split(args.file)[0], encoding="utf-8")
        print(json.dumps(run(path, args.repeat, args.shots, args.qubits)))


if __name__ == "__main__":
    main()
