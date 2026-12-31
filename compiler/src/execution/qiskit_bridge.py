"""QCLang <-> Qiskit execution bridge.

This script is embedded in the `qclang` binary and run with the user's Python
interpreter. It is the only place QCLang touches Qiskit or IBM Quantum.

Protocol: arguments select a command; OpenQASM 3 (for `submit`) is read
from stdin; progress messages go to stderr; the final line on stdout is one
JSON object. Failures print {"error": "..."} and exit with status 1.

Commands
  doctor                         report which packages and credentials are available
  backends  --target T           list backends for target T
  submit    --target T [--backend NAME] --shots N [--optimization-level L] [--no-wait]
            [--timeout SECONDS] [--max-execution-time SECONDS, only for `ibm`]
  job       --job-id ID          status (and counts, if finished) of an IBM job

Targets (all read the circuit with `qiskit.qasm3`, which needs `qiskit` and
`qiskit-qasm3-import`)
  qiskit-sim  ideal local simulation (qiskit.primitives.StatevectorSampler)
  ibm-fake    local noisy simulation of a real IBM device model; needs `qiskit-ibm-runtime` and `qiskit-aer`
  ibm         real IBM Quantum hardware via Qiskit Runtime; needs `qiskit-ibm-runtime` and an IBM Quantum account

Credentials are never passed on the command line. For `ibm` they come from a
saved Qiskit account (QiskitRuntimeService.save_account) or from the
environment variable QISKIT_IBM_TOKEN. QISKIT_IBM_INSTANCE chooses the instance
for both. This script prints no API key. In case the SDK does, WithoutSecrets
hides QISKIT_IBM_TOKEN, the keys in request headers, and CRNs.
"""
import argparse
import json
import os
import re
import sys
import time
import warnings

# SDK warnings (e.g. about fake-device calibration data) would interleave with
# QCLang's own output; real errors are still reported as JSON.
warnings.simplefilter("ignore")


# The CRN of an instance contains the ID of the account, and IBM's SDK writes it into errors and
# log messages. In a URL, its colons are encoded.
CRN = re.compile(r"\bcrn(?::|%3A)[^\s\"'`\\<>(){}\[\],;]*[^\s\"'`\\<>(){}\[\],;.]", re.IGNORECASE)
# The values of `Authorization` in a request.
AUTHORIZATION = re.compile(r"\b(bearer|apikey)\s+[\w.~+/=-]{20,}", re.IGNORECASE)


class BridgeError(Exception):
    pass


def hide_secrets(text):
    token = os.environ.get("QISKIT_IBM_TOKEN", "").strip()
    if len(token) >= 8:  # a shorter one is no API key, and could be part of any word
        text = text.replace(token, "***")
    return AUTHORIZATION.sub(r"\1 ***", CRN.sub("crn:***", text))


class WithoutSecrets:
    """An output stream that applies hide_secrets, also to what the SDK logs."""

    def __init__(self, stream):
        self._stream = stream

    def write(self, text):
        return self._stream.write(hide_secrets(text))

    def __getattr__(self, name):
        return getattr(self._stream, name)


def log(message):
    print(message, file=sys.stderr, flush=True)


def emit(obj):
    print(json.dumps(obj), flush=True)


def require(module, hint):
    try:
        return __import__(module, fromlist=["*"])
    except ImportError as exc:
        raise BridgeError(f"Python package '{module.split('.')[0]}' is not installed ({hint})") from exc


def runtime_service():
    rt = require("qiskit_ibm_runtime", "pip install qiskit-ibm-runtime")
    token = os.environ.get("QISKIT_IBM_TOKEN")
    instance = os.environ.get("QISKIT_IBM_INSTANCE") or None
    try:
        if token:
            return rt.QiskitRuntimeService(channel="ibm_quantum_platform", token=token, instance=instance)
        # Without an instance, the SDK uses the one of the saved account.
        return rt.QiskitRuntimeService(instance=instance)
    except Exception as exc:  # noqa: BLE001 - surface the SDK's own message
        raise BridgeError(
            "Could not connect to IBM Quantum: "
            f"{exc}. Save an account once with QiskitRuntimeService.save_account(token=..., instance=...) "
            "or set QISKIT_IBM_TOKEN (and QISKIT_IBM_INSTANCE)."
        ) from exc


def fake_backend(name):
    fp = require("qiskit_ibm_runtime.fake_provider", "pip install qiskit-ibm-runtime")
    require("qiskit_aer", "pip install qiskit-aer; needed to simulate fake devices")
    cls_name = name or "FakeBrisbane"
    if not cls_name.startswith("Fake"):
        cls_name = "Fake" + cls_name[0].upper() + cls_name[1:]
    if hasattr(fp, cls_name + "V2") and not hasattr(fp, cls_name):
        cls_name += "V2"
    cls = getattr(fp, cls_name, None)
    if cls is None:
        raise BridgeError(f"Unknown fake backend '{name}'. Run `qclang backends --provider ibm-fake`.")
    return cls()


def load_circuit(qasm_text):
    qiskit = require("qiskit", "pip install qiskit")
    require("qiskit_qasm3_import", "pip install qiskit-qasm3-import; needed to read OpenQASM 3")
    from qiskit import qasm3

    try:
        circuit = qasm3.loads(qasm_text)
    except Exception as exc:  # noqa: BLE001
        raise BridgeError(f"Qiskit could not parse the generated OpenQASM: {exc}") from exc
    if circuit.num_clbits == 0:
        raise BridgeError("The program has no measurements, so there is nothing to sample")
    return qiskit, circuit


def check_ibm_limits(circuit):
    """Stop before submission if IBM's devices cannot run an `if` of the circuit.

    https://quantum.cloud.ibm.com/docs/en/ibm-quantum-compute/execute-dynamic-circuits
    """
    problems = {
        "if_else": "an `if` inside another `if`",
        "measure": "a measurement inside an `if`",
        "reset": "a reset inside an `if`",
    }
    found = set()

    def visit(block, inside_if):
        for instruction in block.data:
            operation = instruction.operation
            if inside_if and operation.name in problems:
                found.add(operation.name)
            if operation.name == "if_else":
                for branch in operation.blocks:
                    visit(branch, True)

    visit(circuit, False)
    if found:
        listed = " and ".join(text for name, text in problems.items() if name in found)
        note = " (an `else if` on a measurement counts as one)" if "if_else" in found else ""
        raise BridgeError(
            f"The circuit has {listed}{note}, which IBM's devices do not support. Nothing was submitted. "
            "`--provider local` and `--provider ibm-fake` can run it"
        )


def counts_of(pub_result):
    # A single register would be only a part of the result.
    return dict(pub_result.join_data().get_counts())


def cmd_doctor(_args):
    report = {}
    for module in ["qiskit", "qiskit_qasm3_import", "qiskit_ibm_runtime", "qiskit_aer"]:
        try:
            mod = __import__(module)
            report[module] = getattr(mod, "__version__", "installed")
        except ImportError:
            report[module] = None
    report["python"] = sys.version.split()[0]
    account = None
    if report["qiskit_ibm_runtime"]:
        try:
            from qiskit_ibm_runtime import QiskitRuntimeService

            saved = QiskitRuntimeService.saved_accounts()
            account = "saved account" if saved else None
        except Exception:  # noqa: BLE001
            account = None
        if os.environ.get("QISKIT_IBM_TOKEN"):
            account = "QISKIT_IBM_TOKEN"
    report["ibm_credentials"] = account
    emit(report)


def cmd_backends(args):
    if args.target == "qiskit-sim":
        emit({"backends": [{"name": "statevector_sampler", "qubits": None, "simulator": True}]})
    elif args.target == "ibm-fake":
        fp = require("qiskit_ibm_runtime.fake_provider", "pip install qiskit-ibm-runtime")
        names = sorted(n for n in dir(fp) if n.startswith("Fake") and n.endswith("V2"))
        out = []
        for n in names:
            try:
                out.append({"name": n[:-2], "qubits": getattr(fp, n)().num_qubits, "simulator": True})
            except Exception:  # noqa: BLE001 - some models need optional data
                continue
        emit({"backends": out})
    else:
        service = runtime_service()
        out = []
        for b in service.backends(simulator=False, operational=True):
            try:
                pending = b.status().pending_jobs
            except Exception:  # noqa: BLE001
                pending = None
            out.append({"name": b.name, "qubits": b.num_qubits, "pending_jobs": pending, "simulator": False})
        emit({"backends": sorted(out, key=lambda b: (b["pending_jobs"] is None, b["pending_jobs"] or 0))})


def wait_for(job, timeout):
    start = time.time()
    last = None
    while True:
        status = str(job.status())
        status = status.split(".")[-1]
        if status != last:
            log(f"[provider] job {job.job_id()}: {status}")
            last = status
        if status in ("DONE", "ERROR", "CANCELLED"):
            return status
        if timeout and time.time() - start > timeout:
            return status
        time.sleep(5)


def failure_of(job, status):
    """What the provider says about a job that ended without a result, if anything."""
    if status not in ("ERROR", "CANCELLED"):
        return {}
    try:
        reason = job.error_message()
    except Exception as exc:  # noqa: BLE001 - the status is still worth reporting
        reason = f"the reason could not be fetched ({type(exc).__name__}: {exc})"
    if not reason and status == "ERROR":
        reason = "no reason was given"
    return {"error_message": str(reason).strip()} if reason else {}


def cmd_submit(args):
    qasm_text = sys.stdin.read()
    qiskit, circuit = load_circuit(qasm_text)
    if args.target == "ibm":
        check_ibm_limits(circuit)

    if args.target == "qiskit-sim":
        from qiskit.primitives import StatevectorSampler

        if "if_else" in circuit.count_ops():
            raise BridgeError(
                "Qiskit's StatevectorSampler cannot run a circuit with an `if` on a measurement result. "
                "Use `--provider local`, or `--provider ibm-fake` for a noisy simulation"
            )
        result = StatevectorSampler().run([circuit], shots=args.shots).result()
        emit({"provider": "qiskit-sim", "backend": "statevector_sampler", "job_id": None,
              "status": "DONE", "shots": args.shots, "counts": counts_of(result[0]),
              "qiskit": qiskit.__version__})
        return

    from qiskit.transpiler import generate_preset_pass_manager
    from qiskit_ibm_runtime import SamplerV2

    if args.target == "ibm-fake":
        backend = fake_backend(args.backend)
    else:
        service = runtime_service()
        if args.backend:
            backend = service.backend(args.backend)
        else:
            log("[provider] selecting the least busy operational device...")
            backend = service.least_busy(operational=True, simulator=False, min_num_qubits=circuit.num_qubits)
    if circuit.num_qubits > backend.num_qubits:
        raise BridgeError(f"The circuit needs {circuit.num_qubits} qubits but {backend.name} has {backend.num_qubits}")

    log(f"[provider] transpiling for {backend.name} (optimization level {args.optimization_level})...")
    pass_manager = generate_preset_pass_manager(optimization_level=args.optimization_level, backend=backend)
    isa = pass_manager.run(circuit)
    transpiled = {"depth": isa.depth(), "ops": {k: int(v) for k, v in isa.count_ops().items()}}

    sampler = SamplerV2(mode=backend)
    if args.max_execution_time is not None:
        sampler.options.max_execution_time = args.max_execution_time
    job = sampler.run([isa], shots=args.shots)
    job_id = job.job_id()
    log(f"[provider] submitted job {job_id} to {backend.name} ({args.shots} shots)")
    base = {"provider": args.target, "backend": backend.name, "job_id": job_id,
            "shots": args.shots, "transpiled": transpiled, "qiskit": qiskit.__version__}
    if args.no_wait:
        emit(dict(base, status="SUBMITTED"))
        return
    try:
        status = wait_for(job, args.timeout)
        result = {"counts": counts_of(job.result()[0])} if status == "DONE" else failure_of(job, status)
    except Exception as exc:  # noqa: BLE001 - the job exists, so its id must not get lost
        if args.target != "ibm":
            raise
        raise BridgeError(
            f"Job {job_id} was submitted, but its result could not be fetched: {type(exc).__name__}: {exc}. "
            f"This does not cancel the job. Get the result later with `qclang job {job_id}`"
        ) from exc
    emit(dict(base, status=status, **result))


def cmd_job(args):
    service = runtime_service()
    job = service.job(args.job_id)
    status = str(job.status()).split(".")[-1]
    out = {"provider": "ibm", "job_id": args.job_id, "status": status}
    try:
        out["backend"] = job.backend().name
    except Exception:  # noqa: BLE001
        pass
    if status == "DONE":
        out["counts"] = counts_of(job.result()[0])
    emit(dict(out, **failure_of(job, status)))


def main():
    # Before anything is imported from the SDK: its log messages go to the stream that is there then.
    sys.stdout, sys.stderr = WithoutSecrets(sys.stdout), WithoutSecrets(sys.stderr)
    parser = argparse.ArgumentParser(prog="qclang-qiskit-bridge")
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("doctor")
    p = sub.add_parser("backends")
    p.add_argument("--target", choices=["qiskit-sim", "ibm-fake", "ibm"], required=True)
    p = sub.add_parser("submit")
    p.add_argument("--target", choices=["qiskit-sim", "ibm-fake", "ibm"], required=True)
    p.add_argument("--backend")
    p.add_argument("--shots", type=int, default=1024)
    p.add_argument("--optimization-level", type=int, default=1, choices=[0, 1, 2, 3])
    p.add_argument("--no-wait", action="store_true")
    p.add_argument("--timeout", type=float, default=0)
    p.add_argument("--max-execution-time", type=int)
    p = sub.add_parser("job")
    p.add_argument("--job-id", required=True)
    args = parser.parse_args()
    try:
        {"doctor": cmd_doctor, "backends": cmd_backends, "submit": cmd_submit, "job": cmd_job}[args.command](args)
    except BridgeError as exc:
        emit({"error": str(exc)})
        sys.exit(1)
    except Exception as exc:  # noqa: BLE001 - report unexpected SDK failures as JSON too
        emit({"error": f"{type(exc).__name__}: {exc}"})
        sys.exit(1)


if __name__ == "__main__":
    main()
