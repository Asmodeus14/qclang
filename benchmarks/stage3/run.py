"""Runs all 20 bugs in QCLang, Guppy and Q# and prints the scoreboard.

    python run.py [--qclang PATH] [--jobs N] [--repeat N] [--output FOLDER] [B01 B02 ...]

For every bug and language, the fixed version has to pass, and the buggy version should be
stopped. The programs and their tests run as they are, with nothing added. Tests that
depend on chance are repeated, and count only if every repetition gives the same answer.

The results are written to `results/results.json`, and the exact output of every buggy
version to `results/output/`. If only some bugs are named, nothing is written.
"""
import argparse
import concurrent.futures
import importlib.metadata
import json
import pathlib
import re
import subprocess
import sys

import count_lines

SCRIPTS = pathlib.Path(__file__).resolve().parent
RESULTS = SCRIPTS / "results"
NAMES = {"qclang": "QCLang", "guppy": "Guppy", "qsharp": "Q#"}


def find_qclang(path):
    """The compiler of this repository, unless another one is given."""
    name = "qclang.exe" if sys.platform == "win32" else "qclang"
    path = pathlib.Path(path or SCRIPTS.parents[1] / "compiler" / "target" / "release" / name)
    if not path.exists():
        sys.exit(f"{path} does not exist. Build it with: cargo build --release")
    return path.resolve()


def run_qclang(qclang, path):
    """`qclang check` compiles the program and checks its promises in one step."""
    done = subprocess.run([qclang, "check", path.name], cwd=path.parent, capture_output=True, encoding="utf-8")
    message = done.stderr.strip()
    result = {"stage": None, "message": message, "tests": {}}
    if done.returncode:
        kinds = set(re.findall(r"^error\[(\w+)\]", message, re.M))
        result["stage"] = "test" if kinds == {"promise"} else "compile"
    elif "not checked" in message:
        result["stage"] = "not checked"
    return result


def merge(parts):
    """One result from several runs of the same file."""
    result = next((part for part in parts if part["stage"]), parts[0])
    for name in result["tests"]:
        result["tests"][name] = [sum(n) for n in zip(*(part["tests"][name] for part in parts))]
    return result


def run_other(language, path, repeat):
    command = [sys.executable, SCRIPTS / f"run_{language}.py", path.name, "--repeat", str(repeat)]
    done = subprocess.run(command, cwd=path.parent, capture_output=True, encoding="utf-8")
    if done.returncode:
        raise RuntimeError(f"{path}: {done.stderr[-2000:]}")
    result = json.loads(done.stdout.splitlines()[-1])
    del result["counts"]
    return result


def verdict(language, fixed, buggy):
    """How the bug is caught: at compile time or run time, with or without a test."""
    if fixed["stage"]:
        return "fixed version fails"
    if buggy["stage"] in (None, "not checked"):
        return "missed"
    if any(passed for passed, _ in buggy["tests"].values()):
        return "missed in some runs"
    if buggy["stage"] == "test":
        return "compile time, promise" if language == "qclang" else "run time, test"
    return "compile time, no test" if buggy["stage"] == "compile" else "run time, no test"


def check_that_it_ran(bug, language, fixed, repeat):
    """A test that never ran must not look like one that passed."""
    if language == "qclang":
        ran = re.search(r"[1-9]\d* promises? kept", fixed["message"])
    else:
        ran = fixed["tests"] and all(runs == repeat for _, runs in fixed["tests"].values())
    if not fixed["stage"] and bool(ran) != bool(count_lines.test_lines(bug, language)):
        sys.exit(f"{bug} {language}: the test of the fixed version did not run as expected")


def versions(qclang):
    done = subprocess.run([qclang, "version"], capture_output=True, encoding="utf-8")
    packages = ("guppylang", "selene-sim", "pytest", "qdk")
    return {"qclang": done.stdout.strip()} | {p: importlib.metadata.version(p) for p in packages}


def scoreboard(results):
    rows = [("Bug", *(f"{NAMES[k]} caught" for k in NAMES), *(f"{NAMES[k]} lines" for k in NAMES))]
    for bug, row in results.items():
        rows.append((bug, *(row[k]["caught"] for k in NAMES), *(str(row[k]["test_lines"]) for k in NAMES)))
    caught = [sum(" time, " in row[k]["caught"] for row in results.values()) for k in NAMES]
    lines = [sum(row[k]["test_lines"] for row in results.values()) for k in NAMES]
    rows.append(("Total", *(f"{n} of {len(results)}" for n in caught), *(str(n) for n in lines)))
    widths = [max(len(row[i]) for row in rows) for i in range(7)]
    return "\n".join("  ".join(cell.ljust(w) for cell, w in zip(row, widths)).rstrip() for row in rows)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--qclang", default=None)
    parser.add_argument("--jobs", type=int, default=8)
    parser.add_argument("--repeat", type=int, default=10)
    parser.add_argument("--output", type=pathlib.Path, default=RESULTS)
    parser.add_argument("bugs", nargs="*")
    args = parser.parse_args()
    qclang = find_qclang(args.qclang)

    def job(key):
        bug, version, language, repeat = key
        path = count_lines.ROOT / bug / f"{version}.{count_lines.LANGUAGES[language][0]}"
        if language == "qclang":
            return run_qclang(qclang, path)
        return run_other(language, path, repeat)

    bugs = args.bugs or count_lines.bugs()
    # The repetitions are split into groups of two, so that they can run at the same time
    groups = [min(2, args.repeat - i) for i in range(0, args.repeat, 2)]
    keys = [(b, v, k) for b in bugs for v in ("fixed", "buggy") for k in NAMES]
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        parts = {
            key: [pool.submit(job, (*key, n)) for n in (groups if key[2] == "guppy" else [args.repeat])]
            for key in keys
        }
        done = {key: merge([run.result() for run in runs]) for key, runs in parts.items()}

    results = {}
    for bug in bugs:
        results[bug] = {}
        for language in NAMES:
            fixed, buggy = done[bug, "fixed", language], done[bug, "buggy", language]
            check_that_it_ran(bug, language, fixed, args.repeat)
            results[bug][language] = {
                "caught": verdict(language, fixed, buggy),
                "test_lines": len(count_lines.test_lines(bug, language)),
                "fixed": fixed,
                "buggy": buggy,
            }
    table = scoreboard(results)
    print(table)
    if not args.bugs:
        (args.output / "output").mkdir(parents=True, exist_ok=True)
        data = {"versions": versions(qclang), "repeat": args.repeat, "bugs": results}
        (args.output / "results.json").write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
        (args.output / "scoreboard.txt").write_text(table + "\n", encoding="utf-8")
        for bug, row in results.items():
            for language in NAMES:
                text = row[language]["buggy"]["message"] or "(no error)"
                (args.output / "output" / f"{bug}-{language}.txt").write_text(text + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
