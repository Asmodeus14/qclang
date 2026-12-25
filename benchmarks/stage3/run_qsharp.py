"""Runs one Q# file: the compiler, then `Main`, then every operation marked with `@Test()`.

    python run_qsharp.py FILE [--repeat N] [--without-test] [--shots N]

Prints one line of JSON. `run.py` and `check_programs.py` call this script.
A file that ends in .qasm is run as OpenQASM.
"""
import argparse
import collections
import json
import pathlib
import re

from qdk import openqasm, qsharp

import count_lines


def bits(value):
    """The results of one shot as text, such as 01."""
    if isinstance(value, (list, tuple)):
        return "".join(bits(v) for v in value)
    return {"Zero": "0", "One": "1", "None": ""}[str(value)]


def run(path, repeat, shots, with_test):
    result = {"stage": None, "message": "", "tests": {}, "counts": {}}
    if path.suffix == ".qasm":
        outcomes = openqasm.run(path.read_text(encoding="utf-8"), shots)
        return result | {"counts": collections.Counter(bits(o) for o in outcomes)}
    source = path.read_text(encoding="utf-8") if with_test else count_lines.split(path)[0]
    try:
        qsharp.init()
        qsharp.eval(source)
    except qsharp.QSharpError as error:
        return result | {"stage": "compile", "message": str(error).strip()}
    try:
        result["counts"] = collections.Counter(bits(o) for o in qsharp.run("Main()", shots))
    except qsharp.QSharpError as error:
        return result | {"stage": "run", "message": str(error).strip()}
    for name in re.findall(r"@Test\(\)\s*operation (\w+)", source):
        failed = 0
        for _ in range(repeat):
            try:
                qsharp.run(f"{name}()", 1)
            except qsharp.QSharpError as error:
                failed += 1
                if failed == 1:
                    result |= {"stage": "test", "message": str(error).strip()}
        result["tests"][name] = [repeat - failed, repeat]
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("file", type=pathlib.Path)
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--shots", type=int, default=1)
    parser.add_argument("--without-test", action="store_true")
    args = parser.parse_args()
    print(json.dumps(run(args.file, args.repeat, args.shots, not args.without_test)))


if __name__ == "__main__":
    main()
