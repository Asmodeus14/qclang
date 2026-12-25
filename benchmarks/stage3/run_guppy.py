"""Runs one Guppy file: the compiler, then the program, then every `test_` function.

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

import count_lines


def describe():
    """The error as Guppy or Python would print it."""
    text = io.StringIO()
    with contextlib.redirect_stderr(text):
        sys.excepthook(*sys.exc_info())
    return text.getvalue().strip() or traceback.format_exc().strip()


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
    for name, test in module.items():
        if name.startswith("test_"):
            failed = 0
            for _ in range(repeat):
                try:
                    test()
                except Exception:
                    failed += 1
                    if failed == 1:
                        result |= {"stage": "test", "message": describe()}
            result["tests"][name] = [repeat - failed, repeat]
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
