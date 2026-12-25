# Stage 2 tests

Three textbook programs with [promises](../../docs/language/promises.md). Stage 2 is done when a wrong gate in any of them stops the build, and the error shows the failing line with the expected and the actual result.

```bash
cd compiler
cargo test --test stage2 -- --nocapture --test-threads=1
```

This prints one line per broken program and the score. A plain `cargo test` runs the same tests.

| Program | What it promises |
|---|---|
| `bell_pair.qc` | The percentages for `00`, and the exact Bell state for each of the four inputs |
| `teleportation.qc` | `given any expect same as input`: every state arrives unchanged |
| `deutsch_jozsa.qc` | The oracle gives the right value, and the answer is `00` exactly for the constant functions |

## What is tested

| Score | Passes when |
|---|---|
| Textbook programs building (3) | `check` and `compile` keep every promise, without a warning. `golden.rs` compares the output with the `.qasm` file. |
| Broken programs stopped (16) | `check` and `compile` both exit with status 1, write no file, and report exactly the promises that the bug breaks, each with its line, input, expected and actual result. |
| Single wrong gates noticed (84) | The build fails for every gate that is removed, replaced by another one or turned round. |

The 16 broken programs cover missing, extra and swapped gates. Each program also has a bug that only changes a phase. In `bell_pair.qc` the percentages are then still right, and only the exact states show it.

An additional gate is not tried everywhere, because some change nothing. A `Z` on a new `|0>` is an example.

The expected errors in [`stage2.rs`](../../compiler/tests/stage2.rs) are worked out by hand. Never paste compiler output there.
