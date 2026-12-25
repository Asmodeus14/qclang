# Stage 1 tests

These programs decide whether the compiler gives right answers. Stage 1 is done when all of them pass.

```bash
pip install -r tests/stage1/requirements.txt
cargo build --manifest-path compiler/Cargo.toml
python tests/stage1/run.py
```

The runner prints one line per program and the score, and exits with status 0 only if everything passes.

## What each group requires

| Group | Passes when |
|---|---|
| `features/` (16) | The output has exactly the same effect as the hand-written Qiskit circuit in `expected.py`: the same probability for every combination of measured bits, and the same quantum state afterwards. |
| `unsafe/` (6) | `compile` exits with status 1, writes no `.qasm` file, and gives the expected reason at the expected line. |
| `tests/*.qc` and `examples/*.qc` (12) | The program compiles and Qiskit can read the output. |

Three feature tests are about errors instead of circuits:

* `recursion_error` and `unsupported_error` must be rejected in the same way as the unsafe programs.
* `check_exit_code` must be rejected, and `qclang check` must also agree with `qclang compile` about every other program here.

## Which test covers what

| Stage 1 item | Tests |
|---|---|
| No silent skipping | `gates`, `registers`, `unsupported_error` |
| Rotations | `rotations`, `computed_angles` |
| Assignment | `assignment` |
| Loops | `while_loop`, `break_continue`, `loop_step` |
| Functions | `function_call`, `function_values`, `recursion_error` |
| `if` | `if_number`, `if_measured`, `if_measured_else` |
| Safety checker | everything in `unsafe/` |
| Exit codes | `check_exit_code` |

## How it works

* `expected.py` is worked out from what each program says. Never paste compiler output into it.
* `exact.py` follows every measurement outcome and calculates the result, so there is no random sampling.
* A program that must fail starts with `// expect-error: <text>`. `// error-line` marks the line the error has to name.

Do not change a test to match the compiler. Change it only if the program or its expected answer is wrong.
