# QCLang

A quantum programming language that checks what your code promises. Write next to a function what it should do. The compiler simulates it exactly on every build, and stops if it does something else.

[Try it in your browser](https://asmodeus14.github.io/qclang/), with five short lessons and nothing to install.

```bash
pip install qclang
```

This installs the `qclang` program for Windows and Linux (x86-64). It is a single program without dependencies. On other systems, [build it from source](https://github.com/Asmodeus14/qclang/blob/master/docs/getting-started/installation.md).

This function in `bell.qc` should make a Bell pair, but the two qubits of its `CNOT` are swapped:

```rust
fn bell(q: qreg[2]) -> qreg[2]
    given 00 expect |00> + |11>
{
    H(q[0]);
    CNOT(q[1], q[0]);
    return q;
}

fn main() -> int { return 0; }
```

`qclang check bell.qc` finds it:

```text
error[promise]: 'bell' does not do what it promises
 --> bell.qc:2:5
  |
2 |     given 00 expect |00> + |11>
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = given:    00
  = expected: |00> + |11>
  = actual:   |00> + |10>
  = hint:     look for a missing, extra or swapped gate in the function, or correct the promise
```

`qclang compile bell.qc` writes OpenQASM 3 to `bell.qasm`, which Qiskit and other tools can read. `qclang --help` shows all commands.

To update, use `pip install --upgrade qclang`, not `qclang update`: pip would not notice the change.

* [Documentation](https://github.com/Asmodeus14/qclang/blob/master/docs/README.md)
* [How it compares with Guppy and Q# on 20 real quantum bugs](https://github.com/Asmodeus14/qclang/blob/master/benchmarks/stage3/RESULTS.md): QCLang caught 19, the others all 20
* [Source code and issues](https://github.com/Asmodeus14/qclang)

Apache License 2.0
