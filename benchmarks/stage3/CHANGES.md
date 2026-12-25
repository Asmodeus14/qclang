# Changes after the first run

Every change to a test or a program after the tests ran for the first time is listed here.

**Tests: none.** All tests passed on the fixed version in the first run.

**Programs: none.**

**Runner, after the first run:**

* Guppy tests now run with `pytest` instead of being called directly. The verdicts are the same, but the errors show the values, as a Guppy user would see them.
* The repetitions of a Guppy test are split over several processes, which is faster.
* `run.py` stops if the test of a fixed version did not run.

**Scripts, after the published run:**

* `reproduce.py` and `requirements-lock.txt` are new.
* `run.py` has an option for the output folder, and no longer empties that folder first.
* `count_lines.py` also prints the shorter count without braces, imports and decorators, and the length of the programs. The count for the contest is the same.

**Before the first run:** the tests were committed, and then a function in the Guppy test of B12 got a shorter name, because its line was longer than 100 characters.
