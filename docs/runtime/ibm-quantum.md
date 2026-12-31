# Execution on IBM Quantum

> **`--provider ibm` has never been tried on IBM's live service**, because that needs an account. `--provider ibm-fake` runs on your computer and is tested. If you try the real one, please [tell us how it went](https://github.com/Asmodeus14/qclang/issues/new/choose).

`qclang run --provider ibm` is meant to send your compiled circuit to an IBM quantum computer through IBM's Qiskit Runtime service and to print the measured counts.

```bash
qclang run examples/bell.qc --provider ibm --shots 1024
```

## How it works

```
your .qc  ──qclang──▶  OpenQASM 3    ──Python bridge (Qiskit)──▶  IBM Quantum
                                       1. parse with qiskit.qasm3 (qiskit-qasm3-import)
                                       2. transpile to the device's native gates and qubit layout
                                       3. submit with the SamplerV2 primitive
                                       4. wait, then return counts as JSON
```

QCLang compiles the circuit. The provider runs it. The Python bridge (`compiler/src/execution/qiskit_bridge.py`) is embedded in the `qclang` binary and run with your Python interpreter. It is the only part of QCLang that talks to IBM. QCLang never stores, logs or passes your API key on the command line.

Real devices only accept circuits written in their native gate set (e.g. `ecr`, `rz`, `sx`) and mapped onto their physical qubit connectivity. That step is *transpilation*, and the bridge does it with Qiskit's preset pass manager (`--optimization-level`, default 1).

## One-time setup

1. **Python and packages** (any Python 3.10 or newer):

   ```bash
   python -m venv ~/.qclang-venv
   ~/.qclang-venv/bin/pip install qiskit qiskit-qasm3-import qiskit-ibm-runtime qiskit-aer   # qiskit-aer is only needed for ibm-fake
   ```

   If you use QCLang from PyPI, `pip install "qclang[qiskit]"` installs the same packages next to it. While that virtual environment is active, QCLang finds them by itself, and you can skip the rest of this step.

   Then point QCLang at that interpreter:

   ```bash
   export QCLANG_PYTHON=~/.qclang-venv/bin/python        # Windows: set QCLANG_PYTHON=C:\path\to\venv\Scripts\python.exe
   ```

   Without `QCLANG_PYTHON`, QCLang runs `python3` (Linux/macOS) or `python` (Windows). [Which Python](../cli/configuration.md#which-python) has the details.

2. **An IBM Quantum account.** Create one at [quantum.cloud.ibm.com](https://quantum.cloud.ibm.com/). The Open plan includes a limited amount of free QPU time per month. Copy your **API key** and your instance's **CRN**.

3. **Save the credentials with Qiskit** (stored by Qiskit in `~/.qiskit/qiskit-ibm.json`, not by QCLang):

   ```bash
   $QCLANG_PYTHON -c "from qiskit_ibm_runtime import QiskitRuntimeService as S; S.save_account(channel='ibm_quantum_platform', token='YOUR_API_KEY', instance='YOUR_CRN', set_as_default=True)"
   ```

   Alternatively, set `QISKIT_IBM_TOKEN` (and `QISKIT_IBM_INSTANCE`) in the environment for a single session. `QISKIT_IBM_INSTANCE` also works with a saved account, and replaces its instance.

4. **Check:**

   ```bash
   qclang providers
   ```

   ```
   local        available   built-in statevector simulator
   qiskit-sim   available   ideal simulation, qiskit 2.6.2
   ibm-fake     available   noisy local models of IBM devices
   ibm          available   real hardware; credentials from saved account
   ```

## Usage

```bash
qclang backends --provider ibm                       # devices you can use, least busy first
qclang run prog.qc --provider ibm                    # least busy device, 1024 shots, wait for results
qclang run prog.qc --provider ibm --backend <backend_name> --shots 4000
qclang run prog.qc --provider ibm --no-wait          # print the job id and return immediately
qclang run prog.qc --provider ibm --timeout 600      # stop waiting after 10 min; the job keeps running
qclang run prog.qc --provider ibm --max-execution-time 60   # IBM cancels the job after 60 s of QPU time
qclang job <JOB_ID>                                  # status, and counts once the job is done
```

Results are printed as a histogram and saved to `prog.counts.json`, which includes the job id, the device, the depth and gate counts of the transpiled circuit, and the counts.

**Bit order:** keys are bit strings in Qiskit's convention. The bits of all registers are joined, and the first classical bit that your program creates is the **rightmost** digit. That is usually the first `measure`. See [Registers](execution-model.md#registers) and [Bit order](execution-model.md#bit-order).

**Promises read the other way:** in `given ... expect ...` and its error messages, `q[0]` is the **leftmost** digit. After `X(q[0])` on two qubits that are measured in order, a promise says `10` and the counts say `01`. Both mean that `q[0]` is 1. [QCLang for Qiskit users](qiskit.md) has the complete example.

## Before spending QPU time: `ibm-fake`

```bash
qclang run prog.qc --provider ibm-fake                         # FakeBrisbane by default
qclang run prog.qc --provider ibm-fake --backend FakeSherbrooke
qclang backends --provider ibm-fake
```

`ibm-fake` runs the **same code path** as `ibm` (transpilation to a real device's gates and layout, then the Sampler primitive), but on your machine. It uses a noise model built from that device's published calibration data. It needs no account and costs nothing. Use it to check a program, and to see roughly how noise will affect it, before submitting to hardware.

**It does not catch what IBM's devices do not support inside an `if`.** They reject [an `if` inside another `if`, and a measurement or a reset inside an `if`](https://quantum.cloud.ibm.com/docs/en/ibm-quantum-compute/execute-dynamic-circuits), but `ibm-fake` runs all of these. An `else if` on a measurement counts as an `if` inside another. `--provider ibm` looks for them itself, and stops with an error before it submits anything. Version 0.5.0 submits such a circuit.

`qiskit-sim` is an ideal (noise-free) Qiskit simulation, and `local` is QCLang's built-in simulator. Both are useful for checking that results match what you expect from the program.

Real captured output (the job id is generated locally by the fake device):

![qclang run --provider ibm-fake](../assets/cli-run-ibm-fake.svg)

Condensed:

```
Device circuit : depth 8 after transpilation, ops {"ecr":1,"measure":2,"rz":7,"sx":4}

bits    count    prob
00        940   0.470
11        911   0.456
01         80   0.040      <- errors from the device noise model
10         69   0.035
```

## Costs, queues and limits

* Every `--provider ibm` run consumes QPU time from your IBM Quantum plan. QCLang prints a notice before submitting.
* `--max-execution-time <SECONDS>` limits the QPU time of a job. It counts seconds on the quantum computer, not the time in the queue. [IBM cancels the job](https://quantum.cloud.ibm.com/docs/en/ibm-quantum-compute/max-execution-time) at the limit or a little later, and there are no counts then. Without this option, only IBM's own limit of three hours applies. The option needs version 0.5.1 or newer. `--timeout` is something else: it only ends the waiting.
* Jobs wait in a queue that can take minutes to hours. Use `--no-wait` and `qclang job <id>` to avoid holding a terminal open. Pressing Ctrl-C while waiting does **not** cancel the job.
* Programs must contain at least one measurement.
* Circuits are limited by the device's qubit count and by noise: deep circuits produce mostly noise on current hardware.

## Verification status

* `ibm-fake` and `qiskit-sim` are covered by `compiler/tests/execution.rs`, run with Qiskit 2.6.3, qiskit-qasm3-import 0.6.0, qiskit-ibm-runtime 0.53.0 and qiskit-aer 0.18.4. These tests run when `QCLANG_PYTHON` is set and are skipped otherwise, including in CI.
* The real-hardware path (`--provider ibm`) shares all of its code with `ibm-fake`, except for the account, the choice of the device, the check for `if`s that the devices reject, the limit for the QPU time, and `qclang job`. It has **never** been run against IBM's service, because that requires an account.
* `compiler/tests/ibm.rs` tests those parts with a stand-in for IBM's SDK, also in CI: missing credentials, the instance, hidden keys and CRNs, jobs that fail or still run, a lost connection, the rejected `if`s, and the limit for the QPU time. This shows what QCLang does with the answers of the SDK. It does not show that IBM's service accepts a job.

## Troubleshooting

| Message | Fix |
|---|---|
| `cannot start Python ('python3')` | Install Python, or set `QCLANG_PYTHON` |
| `Python package 'qiskit' is not installed` | `pip install "qclang[qiskit]"`. If you have done that, QCLang uses [another Python](../cli/configuration.md#which-python): activate the virtual environment, or set `QCLANG_PYTHON` |
| `Python package 'qiskit_qasm3_import' is not installed` | `pip install qiskit-qasm3-import` in the interpreter `QCLANG_PYTHON` points to; every Qiskit provider needs it |
| `Python package 'qiskit_ibm_runtime' is not installed` | `pip install qiskit-ibm-runtime` in the interpreter `QCLANG_PYTHON` points to |
| `Unable to find account` | Do setup step 3, or set `QISKIT_IBM_TOKEN` |
| `does not have access to the instance crn:***` | The API key and the instance belong to different accounts. Check `QISKIT_IBM_INSTANCE`, or save the account again |
| `Job <JOB_ID> was submitted, but its result could not be fetched` | The connection failed, not the job. Run `qclang job <JOB_ID>` later |
| `The program has no measurements` | Add `measure(...)` for the qubits you want to read |
| `The circuit needs N qubits but <device> has M` | Choose a larger device with `--backend` |
