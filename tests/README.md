# `tests/` — sample programs

These are the original QCLang sample programs. They are exercised by the CLI's
golden-file runner:

```bash
qclang test tests          # from the repository root
```

For each `*.qc` file, `qclang test` compiles it **without** `-O` and compares
the result with the sibling `*.qasm` file. A file whose first line is
`// expect-error: <text>` must instead fail with an error containing `<text>`.

| File | Status |
|---|---|
| `basic.qc` | Compiles. Purely classical, so the output declares no registers. |
| `bell_state.qc` | Compiles. The `if (r1 == r2)` on measurement results is classical post-processing and produces a warning; it is not part of the QASM. |
| `optimization_test.qc` | Compiles. Try `qclang compile tests/optimization_test.qc -O --show`. |
| `registers.qc` | Compiles. Only even-indexed qubits receive `x`. |
| `test_sim.qc` | Compiles. Also runs with `qclang run tests/test_sim.qc --simulate`. |
| `structs.qc` | **Rejected**: calls a user-defined function (inlining is not implemented). |
| `teleport.qc` | **Rejected**: moves `bob` into `teleport(...)` and then measures it (an affine violation). It would also need classical feed-forward. |

[`stage1/`](stage1/README.md) holds the Stage 1 tests, which compare the compiler with Qiskit.

The Rust test suite lives in [`compiler/tests/`](../compiler/tests); see
[docs/development/testing.md](../docs/development/testing.md).
