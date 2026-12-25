"""Checks that the programs really behave as BUGS.md says, without looking at any test.

The test lines are taken out of every program first. Then `main` is run 4000 times, and
the outcomes are compared with the exact percentages below. The output of QCLang is
OpenQASM, which is run here by the Q# simulator.

Where a language does not let the buggy version run, the check is that it stops it.

    python check_programs.py [--qclang PATH] [B01 B02 ...]
"""
import argparse
import concurrent.futures
import json
import pathlib
import subprocess
import sys
import tempfile

import count_lines
from run import SCRIPTS, find_qclang

SHOTS = 4000
QUBITS = {"B03": 8, "B11": 13}  # that Guppy needs, 6 for all others
STOPPED = "stopped"  # the compiler or the simulator refuses the program


def even(*outcomes):
    return {outcome: 1 / len(outcomes) for outcome in outcomes}


def grover_b03():
    return {f"{i:04b}": (25 if i in (5, 12, 13, 14, 15) else 361) / 4096 for i in range(16)}


def groups(*pairs):
    return {outcome: p for p, outcomes in pairs for outcome in outcomes.split()}


# bug: (outcomes of the fixed version, outcomes of the buggy version, languages that stop the buggy one)
EXPECTED = {
    "B01": ({}, {}, ["guppy", "qsharp"]),
    "B02": (even("01"), {}, ["qclang", "guppy", "qsharp"]),
    "B03": (grover_b03(), groups((27 / 256, "1110 1111"), (24 / 256, "0100 0101 1100 1101"),
            (13 / 256, "0000 0001 1000 1001"), (9 / 256, "0010 0011 0110 0111 1010 1011")), []),
    "B04": (even("0"), even("0", "1"), ["qclang", "guppy"]),
    "B05": (even("0"), {"0": 0.625, "1": 0.375}, []),
    "B06": (even("01", "10"), even("00", "01", "10", "11"), []),
    "B07": (even("000", "111"), even("000", "110"), []),
    "B08": (even("1"), even("0", "1"), []),
    "B09": ({"000": 0.691342, "100": 0.308658}, even("000"), []),
    "B10": (even("01", "10"), even("00", "11"), []),
    "B11": (even("1000", "0100", "0010", "0001"), groups((59 / 512, "0000 1111"),
            (35 / 512, "0001 0010 0100 0111 1000 1011 1101 1110"),
            (19 / 512, "0011 0101 0110 1001 1010 1100")), ["qsharp"]),
    "B12": (even("001"), even("001", "011"), []),
    "B13": (even("000"), {"000": 0.590097, "010": 0.140873, "001": 0.263456, "011": 0.005574}, []),
    "B14": (even("100"), {"100": 0.728553, "101": 0.125, "110": 0.073223, "111": 0.073223}, []),
    "B15": (even("00", "11"), even("00", "01", "10", "11"), []),
    "B16": (even("00000"), even("00000", "10000"), ["qclang", "guppy"]),
    "B17": (even("1011"), {}, ["qclang", "guppy", "qsharp"]),
    "B18": ({f"{i:03b}": 121 / 128 if i == 5 else 1 / 128 for i in range(8)},
            even(*(f"{i:03b}" for i in range(8))), []),
    "B19": (even("1000", "0100", "0010", "0001"),
            {"1000": 0.5, "0100": 0.25, "0010": 0.125, "0001": 0.125}, []),
    "B20": (even("110"), {"110": 0.25, "010": 0.25, "001": 0.213388, "111": 0.213388,
            "101": 0.036612, "011": 0.036612}, []),
}


def call(script, *args):
    done = subprocess.run([sys.executable, SCRIPTS / script, *args], capture_output=True, encoding="utf-8")
    if done.returncode:
        raise RuntimeError(done.stderr[-2000:])
    return json.loads(done.stdout.splitlines()[-1])


def outcomes(qclang, bug, version, language):
    """The counts of `main`, or STOPPED and the message."""
    source = count_lines.ROOT / bug / f"{version}.{count_lines.LANGUAGES[language][0]}"
    options = ["--shots", str(SHOTS), "--without-test"]
    if language == "guppy":
        options += ["--qubits", str(QUBITS.get(bug, 6))]
    if language != "qclang":
        result = call(f"run_{language}.py", source, *options)
        return STOPPED if result["stage"] else result["counts"], result["message"]
    with tempfile.TemporaryDirectory() as folder:
        path = pathlib.Path(folder) / f"{version}.qc"
        path.write_text(count_lines.split(source)[0], encoding="utf-8")
        done = subprocess.run([qclang, "compile", path, "-o", folder], capture_output=True, encoding="utf-8")
        if done.returncode:
            return STOPPED, done.stderr.strip()
        return call("run_qsharp.py", path.with_suffix(".qasm"), "--shots", str(SHOTS))["counts"], ""


def compare(counts, wanted):
    """An empty text if the counts fit the percentages, with room for chance (5 sigma)."""
    size = len(next(iter(wanted)))
    seen = {}
    for bits, n in counts.items():
        seen[bits[-size:]] = seen.get(bits[-size:], 0) + n
    for bits in sorted(wanted.keys() | seen.keys()):
        p = wanted.get(bits, 0)
        room = 5 * (p * (1 - p) / SHOTS) ** 0.5 + (0.5 / SHOTS if p in (0, 1) else 3 / SHOTS)
        if abs(seen.get(bits, 0) / SHOTS - p) > room:
            return f"{bits}: {100 * seen.get(bits, 0) / SHOTS:.1f}% instead of {100 * p:.1f}%"
    return ""


def check(job):
    qclang, bug, version, language = job
    counts, message = outcomes(qclang, bug, version, language)
    fixed, buggy, stops = EXPECTED[bug]
    if version == "buggy" and language in stops:
        problem = "" if counts == STOPPED else "is not stopped"
    elif counts == STOPPED:
        problem = f"is stopped: {message}"
    else:
        wanted = fixed if version == "fixed" else buggy
        problem = compare(counts, wanted) if wanted else ""
    return bug, version, language, problem


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--qclang", default=None)
    parser.add_argument("--jobs", type=int, default=6)
    parser.add_argument("bugs", nargs="*")
    args = parser.parse_args()
    qclang = find_qclang(args.qclang)
    jobs = [(qclang, bug, version, language) for bug in args.bugs or EXPECTED
            for version in ("fixed", "buggy") for language in count_lines.LANGUAGES]
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        results = list(pool.map(check, jobs))
    wrong = [result for result in results if result[3]]
    for bug, version, language, problem in wrong:
        print(f"{bug} {version} {language}: {problem}")
    print(f"{len(results) - len(wrong)} of {len(results)} programs behave as described")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
