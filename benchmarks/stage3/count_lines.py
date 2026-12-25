"""Counts the test lines of every bug, in the same way for all three languages.

A test line is a line between `test:begin` and `test:end` in the fixed version of a
program that is not blank and not a comment. The script stops if

* the buggy version does not contain exactly the same test,
* a test line is longer than 100 characters, or
* a test line holds more than one statement.

Below the total it prints what is left without lines that are only a brace, an import or a
decorator, and how long the programs themselves are. Only the total counts for the contest.

    python count_lines.py
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).parent / "bugs"
LANGUAGES = {"qclang": ("qc", "//"), "guppy": ("py", "#"), "qsharp": ("qs", "//")}


def split(path):
    """The program without its test, and the lines of the test."""
    program, test, inside = [], [], False
    for line in path.read_text(encoding="utf-8").splitlines():
        mark = line.strip().lstrip("/# ")
        if mark in ("test:begin", "test:end"):
            if inside == (mark == "test:begin"):
                sys.exit(f"{path}: unexpected {mark}")
            inside = not inside
        else:
            (test if inside else program).append(line)
    if inside:
        sys.exit(f"{path}: test:end is missing")
    return "\n".join(program) + "\n", test


def test_lines(bug, language):
    """The test lines of one bug, without blank lines and comments."""
    extension, comment = LANGUAGES[language]
    fixed = split(ROOT / bug / f"fixed.{extension}")[1]
    if fixed != split(ROOT / bug / f"buggy.{extension}")[1]:
        sys.exit(f"{bug} {language}: the two versions have different tests")
    lines = [line for line in fixed if line.strip() and not line.strip().startswith(comment)]
    for line in lines:
        code = re.sub(r'"[^"]*"', '""', line).rstrip()
        if len(line) > 100:
            sys.exit(f"{bug} {language}: longer than 100 characters: {line}")
        if ";" in code[:-1] or re.search(r"[{}]\s*\w.*[;}]$", code) and language != "guppy" and "=>" not in code:
            sys.exit(f"{bug} {language}: more than one statement: {line}")
    return lines


def program_lines(bug, language):
    """The lines of the fixed program, without its test, blank lines and comments."""
    extension, comment = LANGUAGES[language]
    program = split(ROOT / bug / f"fixed.{extension}")[0].splitlines()
    return [line for line in program if line.strip() and not line.strip().startswith(comment)]


def bugs():
    return sorted(path.name for path in ROOT.iterdir() if path.is_dir())


def main():
    print("Test lines    " + "".join(f"{language:>9}" for language in LANGUAGES))
    total, essential, program = ({language: 0 for language in LANGUAGES} for _ in range(3))
    for bug in bugs():
        counts = {}
        for language in LANGUAGES:
            lines = test_lines(bug, language)
            counts[language] = len(lines)
            total[language] += len(lines)
            essential[language] += sum(not re.match(r"[{}]$|(import|from|open) |@", line.strip()) for line in lines)
            program[language] += len(program_lines(bug, language))
        print(f"{bug:<14}" + "".join(f"{n:>9}" for n in counts.values()))
    for name, counts in (("Total", total), ("Essential", essential), ("Programs", program)):
        print(f"{name:<14}" + "".join(f"{n:>9}" for n in counts.values()))


if __name__ == "__main__":
    main()
