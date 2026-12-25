# How clear the errors are

A short note on what each language says about the buggy version. The exact output is in [`results/output/`](results/output).

| Bug | QCLang | Guppy | Q# |
|---|---|---|---|
| B01 | **No error** | Names the leaked qubit and its line | Names the line of the qubit that was not `0` |
| B02 | Shows both uses of the register in the call | Shows both uses of the register in the call | Says that the qubits are not unique, with the call stack |
| B03 | Expected and actual percentages, cut off after 8 of 16 | One count that is out of range | Only the tester's message |
| B04 | Shows the measurement and the later uses | Shows the measurement and the later use | Only the tester's message |
| B05 | Shows that a superposition arrives as a random mix | Expected and actual counts, after the test's undo step | Only the tester's message |
| B06 | Expected and actual percentages | Names the outcomes that should not occur | Only the tester's message |
| B07 | Expected and actual percentages | Names the wrong and the missing outcome | Only the tester's message |
| B08 | Expected and actual percentages | Expected and actual counts | Only the tester's message |
| B09 | Names an input and shows the wrong phase | Expected and actual counts, after the test's undo step | Only the tester's message |
| B10 | Expected and actual state | Expected and actual counts, after the test's undo step | Only the tester's message |
| B11 | Expected and actual percentages, cut off after 8 of 16 | Names the outcomes that should not occur | Names the scratch qubit that was not `0`, without a test |
| B12 | Shows the wrong `-i`, but **the hint is misleading** | Expected and actual counts, after the test's undo step | Only the tester's message |
| B13 | Expected and actual percentages | Expected and actual counts | Only the tester's message |
| B14 | Expected and actual percentages | Expected and actual counts | Only the tester's message |
| B15 | Expected and actual state, and for which measurement results | Expected and actual counts, after the test's undo step | Only the tester's message |
| B16 | Shows the measurement and the later uses | Shows the measurement and the later use | Only the tester's message |
| B17 | Says that qubits cannot be compared, and what to do instead | Says that `==` does not exist for a qubit | Says that a qubit was expected and a result was found |
| B18 | Expected and actual percentages | One count that is out of range | Only the tester's message |
| B19 | Expected and actual state | The actual amplitudes, inside a long comparison | Only the tester's message |
| B20 | Expected and actual percentages | Expected and actual counts | Only the tester's message |

## What stands out

* **QCLang** shows the wrong result next to the right one in every promise error. It does not show the line of the mistake, only the line of the promise.
* **QCLang, B12:** the hint says that only the global phase is different and suggests leaving out `exactly`. Following it would hide the bug, because the phase is wrong for two of the eight inputs only.
* **QCLang, B11 and B03:** the lists stop after 8 of 16 outcomes, so some of the wrong ones are not shown.
* **Guppy** has equally clear compiler errors for B02, B04, B16 and B17. For tests, `pytest` shows the counts.
* **Q#** tests say only what the tester wrote, because `CheckOperationsAreEqual` and `CheckAllZero` return just true or false. Its run-time checks for B01, B02 and B11 need no test at all.

## Why QCLang misses B01

The buggy program puts a qubit into superposition and drops it. QCLang allows that by design: a qubit may be used at most once, but it does not have to be measured. This is written in [the ownership rules](../../docs/language/affine-ownership.md#what-is-not-enforced).

A promise does not help. The function returns nothing, and `expect same as` an empty function holds for the buggy version too. With `exactly`, the buggy version is rejected, but so is the fixed one, because it measures.

## Where QCLang needed a workaround

These are part of the programs, not of the tests.

| Bug | Workaround |
|---|---|
| B03 | There is no `reset`. The buggy version leaves the entangled scratch qubits behind and takes new ones, which has the same effect. |
| B15 | An `if` can test only one measured bit, not a whole register. The buggy version tests a bit that is never set. |
| B02, B03, B11, B17, B18, B19 | The Toffoli gate is written out with 15 gates. |
| B09, B12, B13, B14, B19, B20 | Controlled rotations and phases are built from `CNOT` and rotations. |

A register has to get a new name after every function call that uses it. Together, the 20 fixed programs have 671 lines in QCLang, 565 in Guppy and 377 in Q#, without the tests.
