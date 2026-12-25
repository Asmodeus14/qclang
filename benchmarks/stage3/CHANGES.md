# Changes after the first run

Every change to a test or a program after the tests ran for the first time is listed here.

**Tests: none.** All tests passed on the fixed version in the first run.

**Programs: none.**

**Runner, after the first run:**

* Guppy tests now run with `pytest` instead of being called directly. The verdicts are the same, but the errors show the values, as a Guppy user would see them.
* The repetitions of a Guppy test are split over several processes, which is faster.
* `run.py` stops if the test of a fixed version did not run.

**Before the first run:** the tests were committed, and then a function in the Guppy test of B12 got a shorter name, because its line was longer than 100 characters.
