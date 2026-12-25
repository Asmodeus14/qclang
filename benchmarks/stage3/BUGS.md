# Stage 3: the 20 bugs

This list was fixed before any QCLang, Guppy or Q# code was written for these bugs. No bug is added, dropped or swapped after this point, whatever the results are.

**Pass mark:** QCLang catches at least as many of the 20 bugs as Guppy and Q# do with their own test tools, with no more than half the test code.

Outcomes such as `110` are written with `q0` first, so `q0 = 1`, `q1 = 1`, `q2 = 0`. In the circuits, `CX a b` has control `a` and target `b`, and `CP(t) a b` and `CRZ(t) a b` have control `a`.

## The list

| ID | Type | Mistake | Source |
|---|---|---|---|
| B01 | Qubit safety | A qubit in superposition is thrown away | [Stack Overflow 51387285](https://stackoverflow.com/questions/51387285) (Q#) |
| B02 | Qubit safety | The same qubits are passed twice to one operation | [Quantum Computing SE 38201](https://quantumcomputing.stackexchange.com/questions/38201) |
| B03 | Qubit safety | Scratch qubits are reset while still entangled | [Quantum Computing SE 5959](https://quantumcomputing.stackexchange.com/questions/5959), Bugs4Q |
| B04 | Qubit safety | The message qubit is measured before it is teleported | [Stack Overflow 65733183](https://stackoverflow.com/questions/65733183) |
| B05 | Missing or wrong gate | Teleportation without the `H` that makes the Bell pair | [Quantum Computing SE 15538](https://quantumcomputing.stackexchange.com/questions/15538) |
| B06 | Missing or wrong gate | A second `H` where an `X` belongs in a Bell pair | [Stack Overflow 62661255](https://stackoverflow.com/questions/62661255), Bugs4Q |
| B07 | Missing or wrong gate | One `CNOT` too many in a three-qubit GHZ state | [Stack Overflow 49458157](https://stackoverflow.com/questions/49458157) (Q#) |
| B08 | Missing or wrong gate | Rotation about the wrong axis | [Stack Overflow 50656649](https://stackoverflow.com/questions/50656649) (Q#) |
| B09 | Wrong qubit or order | Control and target swapped in two controlled rotations | [Qiskit issue 5580](https://github.com/Qiskit/qiskit/issues/5580), Bugs4Q |
| B10 | Wrong qubit or order | The start state is prepared on the wrong qubit | [Quantum Computing SE 15925](https://quantumcomputing.stackexchange.com/questions/15925), Bugs4Q |
| B11 | Wrong qubit or order | Scratch qubits are undone in the wrong order | [Quantum Computing SE 11863](https://quantumcomputing.stackexchange.com/questions/11863) |
| B12 | Relative phase | `RX(pi/2)` used as the square root of `X` in a Toffoli | [Quantum Computing SE 13483](https://quantumcomputing.stackexchange.com/questions/13483) |
| B13 | Relative phase | `CRZ` used instead of `CP` in an inverse QFT | [Quantum Computing SE 37124](https://quantumcomputing.stackexchange.com/questions/37124) |
| B14 | Relative phase | The two angles of an inverse QFT are swapped | [Quantum Computing SE 15134](https://quantumcomputing.stackexchange.com/questions/15134) |
| B15 | Measurement and control | Corrections wait for a value that never comes | [Quantum Computing SE 11338](https://quantumcomputing.stackexchange.com/questions/11338) |
| B16 | Measurement and control | The state is measured before it is used | [Qiskit Aer issue 135](https://github.com/Qiskit/qiskit-aer/issues/135), Bugs4Q |
| B17 | Measurement and control | A classical `if` on a qubit instead of a control | [Quantum Computing SE 9871](https://quantumcomputing.stackexchange.com/questions/9871), Bugs4Q |
| B18 | Algorithm logic | The Grover oracle marks two answers instead of one | [Quantum Computing SE 17043](https://quantumcomputing.stackexchange.com/questions/17043) |
| B19 | Algorithm logic | W state built with equal splits, so the weights are uneven | [Quantum Computing SE 12410](https://quantumcomputing.stackexchange.com/questions/12410) (Q#) |
| B20 | Algorithm logic | Phase estimation with a wrong inverse QFT | [Quantum Computing SE 9246](https://quantumcomputing.stackexchange.com/questions/9246), Bugs4Q |

By type: 4 qubit safety, 4 missing or wrong gates, 3 wrong qubit or order, 3 relative phase, 3 measurement and control, 3 algorithm logic.

## Details

### Qubit safety

**B01. A qubit in superposition is thrown away**
- **Mistake:** the operation puts a new qubit into superposition with `H` and ends. Q# stops with "Released qubits are not in zero state".
- **Intended:** the qubit is measured and reset, so it is `0` when the operation gives it back.
- **Circuit:** `H q0`, then the qubit goes out of use. Fixed: `H q0`, measure, reset.

**B02. The same qubits are passed twice to one operation**
- **Mistake:** an elliptic-curve program calls its division with one register as both divisor and remainder. The controlled subtraction inside then uses one qubit as control and target of the same gate. Qiskit stops with "duplicate qubit arguments".
- **Intended:** divisor and remainder are separate registers.
- **Circuit:** `subtract(a, b, c)` is `CCX c b[i] a[i]` for every `i`, with two qubits per register. Buggy: `subtract(r, r, c)`. Fixed: `subtract(r, d, c)`. With `c = 1`, `r = 10` and `d = 11`, `r` becomes `01`.

**B03. Scratch qubits are reset while still entangled**
- **Mistake:** a Grover search uses three scratch qubits and clears them with `reset`. They are still entangled with the search qubits, so the reset also collapses the search.
- **Intended:** the scratch qubits are cleared by running their gates backwards. After two rounds, each of the 5 solutions then has 25/4096 (0.61%) and each of the other 11 values has 361/4096 (8.81%). These are the asker's own hand-worked values.
- **Buggy result:** the solutions have 49.2% in total instead of 3.05%.
- **Circuit:** 4 search qubits, 1 phase qubit, 3 scratch qubits, and the oracle `(s0 and s1) or (s1 and not s2 and s3)`. The gates are those of the question and of its accepted answer.

**B04. The message qubit is measured before it is teleported**
- **Mistake:** the message is measured at the start, to compare it with the result later. This destroys the superposition that should be sent.
- **Intended:** the message `|+>` arrives on `q2` unchanged.
- **Buggy result:** `q2` is a random `0` or `1`, with fidelity 0.5.
- **Circuit:** prepare the message on `q0`; measure `q0`; `H q1`, `CX q1 q2`, `CX q0 q1`, `H q0`; measure `q0` and `q1`; `X` and `Z` corrections on `q2`. Fixed: without the first measurement.

### Missing or wrong gate

**B05. Teleportation without the `H` that makes the Bell pair**
- **Mistake:** `H q1` is missing before `CX q1 q2`. The percentages look right for the message in the question (75% and 25%), so the mistake is easy to miss.
- **Intended:** any message on `q0` arrives on `q2` unchanged.
- **Buggy result:** fidelity 0.625 for the message in the question, 0.5 for `|+>`.
- **Circuit:** as in B04, without the first measurement and without `H q1`.

**B06. A second `H` where an `X` belongs in a Bell pair**
- **Mistake:** both qubits get an `H` before the `CNOT`.
- **Intended:** `01` and `10` with 50% each, never `00` or `11`.
- **Buggy result:** all four outcomes with 25%.
- **Circuit:** `H q0`, `H q1`, `CX q0 q1`. Fixed: `H q0`, `X q1`, `CX q0 q1`.

**B07. One `CNOT` too many in a three-qubit GHZ state**
- **Mistake:** the third qubit is entangled twice, which takes it out of the state again.
- **Intended:** all three qubits always agree: `000` and `111` with 50% each.
- **Buggy result:** `000` and `110` with 50% each.
- **Circuit:** `H q0`, `CX q0 q1`, `CX q0 q2`, `CX q1 q2`. Fixed: without the last gate.

**B08. Rotation about the wrong axis**
- **Mistake:** after an `H`, a rotation about Z should make the result certain. It only changes the phase.
- **Intended:** the measurement gives `1` with 100%.
- **Buggy result:** `0` and `1` with 50% each.
- **Circuit:** `H q0`, `RZ(-pi/2) q0`. Fixed: `H q0`, `RY(pi/2) q0`.

### Wrong qubit or order

**B09. Control and target swapped in two controlled rotations**
- **Mistake:** two circuits should be the same, but one has the control on the wrong side. The reply on the issue points this out.
- **Intended:** `q0` controls `RZ(pi/2)` on `q1` and `RZ(pi/4)` on `q2`.
- **Buggy result:** with only `q0` at `1`, the phase compared with `000` is 0 instead of `-3 pi/8`.
- **Circuit:** `CRZ(pi/2) q2 q0`, `CRZ(pi/4) q2 q1`. Fixed: `CRZ(pi/2) q0 q1`, `CRZ(pi/4) q0 q2`.

**B10. The start state is prepared on the wrong qubit**
- **Mistake:** Qiskit reads `01` from the right, so the `1` lands on `q0` instead of `q1`.
- **Intended:** the Bell state `(|01> + |10>) / sqrt(2)`.
- **Buggy result:** `(|00> - |11>) / sqrt(2)`.
- **Circuit:** `X q0`, `H q0`, `CX q0 q1`. Fixed: `X q1`, `H q0`, `CX q0 q1`.

**B11. Scratch qubits are undone in the wrong order**
- **Mistake:** a Grover oracle adds four bits in two steps, A then B. To clean up, it runs A then B again instead of B then A backwards. The scratch qubits stay entangled with the search.
- **Intended:** after the oracle, all scratch qubits are `0`. After one Grover round, `1000`, `0100`, `0010` and `0001` have 25% each.
- **Buggy result:** `0000` and `1111` are the most likely outcomes with 11.5% each. The four right answers have 6.8% each.
- **Circuit:** 13 qubits: 4 search qubits, 4 + 3 qubits for the sums, 1 helper and 1 phase qubit. The gates are those of the picture in the question.

### Relative phase

**B12. `RX(pi/2)` used as the square root of `X` in a Toffoli**
- **Mistake:** `RX(pi/2)` applied twice gives `-iX`, not `X`. With a control, the `-i` can be observed.
- **Intended:** exactly a Toffoli with controls `q1`, `q2` and target `q0`.
- **Buggy result:** the target flips correctly, but the states with both controls at `1` get an extra factor `-i`.
- **Circuit:** `CRX(pi/2) q1 q0`, `CX q2 q1`, `CRX(-pi/2) q1 q0`, `CX q2 q1`, `CRX(pi/2) q2 q0`. Fixed: with the true square root of `X` and its inverse.

**B13. `CRZ` used instead of `CP` in an inverse QFT**
- **Mistake:** without a control, `RZ` and a phase gate do the same. With a control, they do not.
- **Intended:** the circuit undoes a QFT. A QFT of `101` followed by this circuit gives `101` with 100%.
- **Buggy result:** `101` with only 59%.
- **Circuit:** three qubits: `SWAP q0 q2`; for each `i`, `CRZ(-pi / 2^(i-j)) i j` for `j = i-1` down to `0`, then `H i`. Fixed: with `CP`.

**B14. The two angles of an inverse QFT are swapped**
- **Mistake:** phase estimation of the `T` gate, with `-pi/4` between neighbouring qubits and `-pi/2` between the outer two. It should be the other way round.
- **Intended:** `100` with 100%, which means phase 1/8 because `q0` is the lowest bit.
- **Buggy result:** `100` with 72.9%.
- **Circuit:** `H` on `q0`, `q1`, `q2`; `X q3`; controlled `T` on `q3` once from `q0`, twice from `q1`, four times from `q2`; `SWAP q0 q2`; `H q0`; `CP(-pi/4) q0 q1`; `H q1`; `CP(-pi/2) q0 q2`; `CP(-pi/4) q1 q2`; `H q2`. Fixed: `-pi/2`, `-pi/4`, `-pi/2`.

### Measurement and control

**B15. Corrections wait for a value that never comes**
- **Mistake:** in entanglement swapping, the `X` and `Z` corrections test whether the whole classical register equals 1. The two results are stored in bits 2 and 1, so this is never true and neither correction runs.
- **Intended:** `X q3` runs when `q2` gave `1`, and `Z q3` runs when `q1` gave `1`. `q0` and `q3` are then in the Bell state `(|00> + |11>) / sqrt(2)`.
- **Buggy result:** `q0` and `q3` agree only half of the time, with fidelity 0.25.
- **Circuit:** `H q0`, `H q2`, `CX q0 q1`, `CX q2 q3`, `CX q1 q2`, `H q1`; measure `q2`; `X q3` if the register equals 1; measure `q1`; `Z q3` if the register equals 1.

**B16. The state is measured before it is used**
- **Mistake:** a five-qubit GHZ state is measured, and then its state is read. The measurement has already collapsed it.
- **Intended:** the program delivers `(|00000> + |11111>) / sqrt(2)`.
- **Buggy result:** `00000` or `11111`, at random.
- **Circuit:** `H q0`, `CX q0 q1`, `CX q1 q2`, `CX q2 q3`, `CX q3 q4`, then measure all. Fixed: without the measurement.

**B17. A classical `if` on a qubit instead of a control**
- **Mistake:** the program tests `if (q1 == 1)` on a qubit that was never measured. In Python this is always false, so the `X` on `q0` is never added.
- **Intended:** two gates, in this order: `q0` flips when both coins and `q1` are `1`, then `q1` flips when both coins are `1`. This adds 1 to the number `q0 q1` when both coins are `1`, and changes nothing otherwise.
- **Buggy result:** `q1` always flips, whatever the coins are, and `q0` never does.
- **Circuit:** `CCX s0 s1 q1`; `if (q1 == 1) X q0`; `X q1`; `CCX s0 s1 q1`. Fixed: `CCX s0 s1 h`, `CCX q1 h q0`, `CCX s0 s1 h`, `CCX s0 s1 q1` with a helper `h`.

### Algorithm logic

**B18. The Grover oracle marks two answers instead of one**
- **Mistake:** `CZ q0 q2` is meant to mark only `101`, but it marks `111` as well.
- **Intended:** after two rounds, `101` has 94.5%.
- **Buggy result:** all eight outcomes with 12.5%.
- **Circuit:** `H` on all three qubits, then two rounds of the oracle and the usual diffuser. Fixed oracle: `X q1`, `CCZ q0 q1 q2`, `X q1`.

**B19. W state built with equal splits**
- **Mistake:** every step splits what is left with a controlled `H`, so later qubits get less and less.
- **Intended:** the four-qubit W state: `1000`, `0100`, `0010` and `0001` with 25% each and equal phases.
- **Buggy result:** 50%, 25%, 12.5% and 12.5%.
- **Circuit:** `H q0`; `H q1` if `q0` is `0`; `H q2` if `q0`, `q1` are `0`; `X q3` if `q0`, `q1`, `q2` are `0`. Fixed: rotations that split off 1/4, 1/3 and 1/2.

**B20. Phase estimation with a wrong inverse QFT**
- **Mistake:** the swap is missing, and each `H` comes after its controlled phases instead of before them.
- **Intended:** for the phase 0.75 and three counting qubits, `110` with 100%.
- **Buggy result:** `110` with 25%, and five other outcomes.
- **Circuit:** `X q3`; `H` on `q0`, `q1`, `q2`; `CP(2 pi 0.75 * 2^(2-i)) i q3` for each `i`; then the inverse QFT of the question. Fixed: the inverse QFT of the answer.

## How the bugs were chosen

A bug had to pass all of these:

1. A user posted it publicly, and the mistake is in the user's own program, not in a library.
2. An answer, a reply, the asker or the error message shows what is wrong.
3. The wrong result can be seen. Every buggy and fixed circuit was rebuilt in Qiskit 2.6.3, which does not take part in the contest, and gave the results listed above. For B01 and B02 the check was the wrong state at the end and the error message.
4. It is a mistake in gates, qubits, measurements or classical conditions. Wrong use of one library's functions does not count.
5. It is not the same mistake as a bug that is already in the list.

The search started with [Bugs4Q](https://github.com/Z-928/Bugs4Q) (commit `bb853b8`), then went on to Quantum Computing Stack Exchange and Stack Overflow. No bug was left out because a language might handle it well or badly.

### Bugs4Q entries that were not used

| Entry | Why not |
|---|---|
| [SE 4260](https://quantumcomputing.stackexchange.com/questions/4260) | The version that runs already behaves as intended |
| [SE 8893](https://quantumcomputing.stackexchange.com/questions/8893), [SO 63283443](https://stackoverflow.com/questions/63283443) | The circuit is right, the result was read in the wrong bit order |
| [SO 60918011](https://stackoverflow.com/questions/60918011) | The simulator is called before the last measurement is added, and the accepted answer names another cause |
| [SO 63342432](https://stackoverflow.com/questions/63342432) | A question about how to do something, without a mistake |
| [SE 15711](https://quantumcomputing.stackexchange.com/questions/15711) | The posted code cannot run, because two names are not defined |
| [SE 14945](https://quantumcomputing.stackexchange.com/questions/14945), [SE 14286](https://quantumcomputing.stackexchange.com/questions/14286), [Cirq 3549](https://github.com/quantumlib/Cirq/issues/3549), [Aer 664](https://github.com/Qiskit/qiskit-aer/issues/664) | Wrong use of a Cirq or Qiskit function |
| All others | Library faults, how-to questions, drawing, plotting, hardware, versions and error messages of Qiskit, Cirq or Q# |

### Other posts that repeat a bug in the list

| Post | Same mistake as |
|---|---|
| [SE 6760](https://quantumcomputing.stackexchange.com/questions/6760) | B03 |
| [SO 78270277](https://stackoverflow.com/questions/78270277) | B10 |
| [SE 10022](https://quantumcomputing.stackexchange.com/questions/10022), [SE 6319](https://quantumcomputing.stackexchange.com/questions/6319) | B13 |
| [SE 41358](https://quantumcomputing.stackexchange.com/questions/41358) | B18 |

### Usable bugs that did not get a place

There were more usable bugs than places. These were left out to keep the types balanced and to avoid more bugs of the same algorithm.

| Post | Mistake |
|---|---|
| [SE 23528](https://quantumcomputing.stackexchange.com/questions/23528) | Phase estimation: the inverse QFT runs on two of the three counting qubits |
| [SE 21138](https://quantumcomputing.stackexchange.com/questions/21138) | Phase estimation: the controlled powers are in reversed order |
| [SE 34352](https://quantumcomputing.stackexchange.com/questions/34352) | Quantum adder: the QFT is built with swaps that the adder does not expect |
| [SE 34769](https://quantumcomputing.stackexchange.com/questions/34769) | A controlled phase gate is built from wrong rotations |
| [SE 16888](https://quantumcomputing.stackexchange.com/questions/16888) | The phase angle is also used as the rotation angle when a state is prepared |
| [SE 8412](https://quantumcomputing.stackexchange.com/questions/8412) | Scratch qubits are released without undoing their gates |
| [SE 13822](https://quantumcomputing.stackexchange.com/questions/13822) | Grover search with one round too many |
| [SE 37348](https://quantumcomputing.stackexchange.com/questions/37348) | Grover search: three `CNOT`s instead of one gate with three controls |

### Changes to the originals

| ID | Change |
|---|---|
| B02 | Cut down to the one operation that fails, with two qubits per register instead of 32. The operation was found by reading the code. The full program was not run. |
| B04 | The question also lacks the `H` of B05. Both versions have it here, so only the early measurement is tested. |
| B11 | One Grover round instead of two. With 4 answers among 16 values, two rounds end in equal percentages even when the oracle is right. |
| B13 | Three qubits. The question leaves the number open. |
| B17 | The question does not say which of its two gates comes first. The order follows its code. |
| B20 | Phase 0.75 instead of 0.78, so the right answer is exact. The answer uses 0.75 too. |

## Rules for the contest

- **QCLang** runs as merged in `master` at `e05a93f`. The compiler is not changed during the contest.
- **Guppy** is `guppylang` 1.3.0 with the `selene-sim` 0.3.8 emulator. It uses its own checks at compile time, `state_output` and emulator runs.
- **Q#** is the `qdk` 1.35.0 package. It uses `CheckOperationsAreEqual`, `CheckZero`, `Fact`, state dumps and repeated runs. `AssertMeasurementProbability` belonged to the old kit and no longer exists.
- **Same task for all three.** Every language gets a buggy and a fixed version of each bug, and its test checks the intended behaviour written above.
- **The mistake stays the same.** The buggy version makes the mistake as a user of that language would make it, and shows the buggy result above.
- **What counts as caught:** the fixed version passes, and the buggy version is stopped by the compiler or by the test because of this mistake. An error about a missing feature is not a catch.
- **No tuning.** A test is written from the intended behaviour. After the first run it may only be changed if it fails on the fixed version, and the change is recorded.
- **Test lines** are the non-blank, non-comment lines that exist only for the test: promises, assertions, code that runs the test, and imports that only the test needs. They are written one statement per line and counted by one script for all three languages. A bug that the compiler catches without a test costs 0 lines in every language.
- **The comparison** is with each rival separately. QCLang has to catch at least as many bugs as each of them, and its total of test lines may be at most half of each rival's total.
- Every result is published, including those that QCLang loses.

## Known weak points

- The list was put together by the QCLang project, which knows what QCLang can do. The usable bugs that were left out are named above for that reason. Other posts that were read and did not fit are not listed one by one.
- Four bugs come from Q# users and the other 16 from users of Qiskit, IBM's composer or Quirk. No public question by a Guppy user was found on either site.
- B02 has no answer. The error message and the code show the mistake.
- The accepted answer to B17 gives the right circuit but does not mention the `if`.
- Some topics return: Grover in B03, B11 and B18, teleportation in B04 and B05, phase estimation in B14 and B20. The mistakes are different.
- QCLang has no built-in Toffoli or controlled rotation. Its programs need more gates for B02, B03, B09, B11 to B14 and B17 to B20. These lines belong to the program and are not counted as test lines, but the results will mention them.

The descriptions are in our own words. The posts belong to their authors and are under the Creative Commons licences of the two sites. Bugs4Q is under the Apache License 2.0.
