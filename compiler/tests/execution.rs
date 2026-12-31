//! Execution providers.
//!
//! The `local` provider is always tested. Qiskit-backed providers
//! (`qiskit-sim`, `ibm-fake`) are tested only when `QCLANG_PYTHON` points at
//! an interpreter with the packages installed; otherwise those tests print a
//! note and pass. `ibm.rs` tests the `ibm` provider with a stand-in for IBM's
//! SDK. No test uses real hardware.
mod common;
use common::main_with;
use qclang_compiler::execution::{self, Provider, RunRequest};
use qclang_compiler::Compiler;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn request(provider: Provider, shots: usize) -> RunRequest {
    RunRequest {
        provider,
        backend: None,
        shots,
        optimization_level: 1,
        wait: true,
        timeout_secs: 0,
        max_execution_secs: None,
    }
}

fn run(src: &str, provider: Provider, shots: usize) -> execution::ExecutionResult {
    let res = Compiler::compile_with_stats(src, false).expect("compiles");
    execution::execute(&res.qasm, &res.ir, &request(provider, shots)).expect("executes")
}

/// X on q[0] only; c[0] <- q[0], c[1] <- q[1]. Expected outcome "01" (c[1] c[0]).
fn order_program() -> String {
    main_with(
        "qreg q[2] = |00>; X(q[0]); mut cbit c[2]; c[0] = measure(q[0]); c[1] = measure(q[1]);",
    )
}

fn bell_program() -> String {
    main_with("qubit a = |0>; qubit b = |0>; H(a); CNOT(a, b); let x: cbit = measure(a); let y: cbit = measure(b);")
}

/// A fresh, empty scratch directory under the target directory.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Is a Qiskit environment configured for these tests?
fn qiskit_available(packages: &[&str]) -> bool {
    if std::env::var_os("QCLANG_PYTHON").is_none() {
        eprintln!("note: QCLANG_PYTHON not set; skipping Qiskit-backed execution test");
        return false;
    }
    match execution::doctor() {
        Ok(report) => {
            let ok = packages.iter().all(|p| report[*p].is_string());
            if !ok {
                eprintln!("note: missing {:?} in QCLANG_PYTHON; skipping", packages);
            }
            ok
        }
        Err(e) => {
            eprintln!("note: Qiskit bridge unavailable ({}); skipping", e);
            false
        }
    }
}

#[test]
fn local_provider_counts_use_qiskit_bit_order() {
    let r = run(&order_program(), Provider::Local, 50);
    assert_eq!(r.status, "DONE");
    assert_eq!(
        r.counts.unwrap().into_iter().collect::<Vec<_>>(),
        vec![("01".to_string(), 50)]
    );
}

#[test]
fn local_provider_bell_statistics() {
    let r = run(&bell_program(), Provider::Local, 2000);
    let counts = r.counts.unwrap();
    assert!(
        counts.keys().all(|k| k == "00" || k == "11"),
        "{:?}",
        counts
    );
    let p00 = *counts.get("00").unwrap_or(&0) as f64 / 2000.0;
    assert!((0.4..0.6).contains(&p00), "p(00) = {}", p00);
}

#[test]
fn local_provider_honours_initial_state_and_rotations() {
    // |1> then RY(pi): back to |0> with certainty.
    let r = run(
        &main_with("qubit a = |1>; RY(3.141592653589793, a); let m: cbit = measure(a);"),
        Provider::Local,
        100,
    );
    assert_eq!(r.counts.unwrap().get("0"), Some(&100));
}

/// `a` is 1, so only the marked gates run: `b` ends as 1 and `d` as 0. The
/// qubit in the branch that does not run must not shift the later ones.
fn measured_if_program() -> String {
    main_with(
        "qubit a = |1>; qubit b = |0>;
         let r: cbit = measure(a);
         if (r == 0) { qubit t = |1>; X(b); let u: cbit = measure(t); } else { X(b); }
         qubit d = |1>;
         if (r == 1) { X(d); }
         let s: cbit = measure(b);
         let t: cbit = measure(d);",
    )
}

#[test]
fn local_provider_runs_only_the_branch_that_applies() {
    let r = run(&measured_if_program(), Provider::Local, 50);
    assert_eq!(r.counts.unwrap().get("0101"), Some(&50));
}

#[test]
fn teleport_sample_moves_any_state() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/teleport.qc");
    let source = fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    // The program itself sends |1>. Bit 2 (the leftmost) is the received qubit.
    let received = |src: &str, bit: char| {
        let counts = run(src, Provider::Local, 200).counts.unwrap();
        // The two results of the Bell measurement are random.
        assert_eq!(counts.len(), 4, "{:?}", counts);
        assert!(counts.keys().all(|k| k.starts_with(bit)), "{:?}", counts);
    };
    received(&source, '1');

    // Prepare a state from |0>, send it, undo the preparation: always 0.
    for (prepare, undo) in [
        ("", ""),
        ("H(msg);", "H(received);"),
        (
            "RY(1.1, msg); RZ(0.7, msg);",
            "RZ(-0.7, received); RY(-1.1, received);",
        ),
    ] {
        let message = "qubit msg = |1>;";
        let result = "let result: cbit";
        assert!(source.contains(message) && source.contains(result));
        let src = source
            .replace(message, &format!("qubit msg = |0>; {}", prepare))
            .replace(result, &format!("{} {}", undo, result));
        received(&src, '0');
    }
}

#[test]
fn program_without_measurements_cannot_be_sampled() {
    let res = Compiler::compile_with_stats(&main_with("qubit a = |0>; H(a);"), false).unwrap();
    let err = execution::execute(&res.qasm, &res.ir, &request(Provider::Local, 10)).unwrap_err();
    assert!(err.contains("no measurements"));
}

#[test]
fn zero_shots_rejected() {
    let res = Compiler::compile_with_stats(&bell_program(), false).unwrap();
    assert!(execution::execute(&res.qasm, &res.ir, &request(Provider::Local, 0)).is_err());
}

#[test]
fn missing_python_is_reported() {
    // Run the CLI with an interpreter that does not exist.
    let dir = scratch("exec_missing_python");
    let file = dir.join("bell.qc");
    fs::write(&file, bell_program()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_qclang"))
        .args([
            "run",
            file.to_str().unwrap(),
            "--provider",
            "qiskit-sim",
            "--no-color",
        ])
        .env("QCLANG_PYTHON", "definitely-not-a-python-interpreter")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot start Python"));
}

#[test]
fn cli_run_with_local_provider_writes_counts() {
    let dir = scratch("exec_cli_local");
    let file = dir.join("order.qc");
    fs::write(&file, order_program()).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_qclang"))
        .args([
            "run",
            file.to_str().unwrap(),
            "--provider",
            "local",
            "--shots",
            "20",
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("order.counts.json")).unwrap()).unwrap();
    assert_eq!(json["counts"]["01"], 20);
}

#[test]
fn cli_rejects_unknown_provider() {
    let out = Command::new(env!("CARGO_BIN_EXE_qclang"))
        .args(["run", "x.qc", "--provider", "aws"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn qiskit_sim_matches_local_provider() {
    if !qiskit_available(&["qiskit", "qiskit_qasm3_import"]) {
        return;
    }
    let r = run(&order_program(), Provider::QiskitSim, 100);
    assert_eq!(r.status, "DONE");
    assert_eq!(r.counts.unwrap().get("01"), Some(&100));
    let r = run(&bell_program(), Provider::QiskitSim, 1000);
    assert!(r.counts.unwrap().keys().all(|k| k == "00" || k == "11"));

    // Qiskit's ideal sampler has no `if`; say what to use instead.
    let res = Compiler::compile_with_stats(&measured_if_program(), false).unwrap();
    let request = request(Provider::QiskitSim, 10);
    let err = execution::execute(&res.qasm, &res.ir, &request).unwrap_err();
    assert!(err.contains("--provider local"), "{}", err);
}

/// The final state of every gate, for every input, against the state that Qiskit computes from the
/// emitted OpenQASM. The bridge only samples, so this asks Qiskit directly.
#[test]
fn every_gate_has_the_same_state_in_qiskit() {
    if !qiskit_available(&["qiskit", "qiskit_qasm3_import"]) {
        return;
    }
    const COMPARE: &str = r#"
import json, sys
from qiskit import qasm3
from qiskit.quantum_info import Statevector

cases = json.load(sys.stdin)
for case in cases:
    circuit = qasm3.loads(case["qasm"])
    # Qiskit writes the first qubit on the right.
    state = Statevector(circuit.reverse_bits()).data
    want = [complex(*a) for a in case["state"]]
    worst = max(abs(a - b) for a, b in zip(state, want, strict=True))
    if worst > 1e-9:
        sys.exit(f"{case['gate']} differs by {worst}: Qiskit has {state}, QCLang has {want}")
print(len(cases))
"#;
    let mut cases = Vec::new();
    for gate in [
        "H(q[0]);",
        "X(q[1]);",
        "Y(q[2]);",
        "Z(q[0]);",
        "S(q[1]);",
        "Sdg(q[2]);",
        "T(q[0]);",
        "Tdg(q[1]);",
        "SX(q[2]);",
        "P(0.7, q[0]);",
        "RX(0.7, q[1]);",
        "RY(0.7, q[2]);",
        "RZ(0.7, q[0]);",
        "U(1.1, 0.4, -2.3, q[1]);",
        "CNOT(q[0], q[1]);",
        "CY(q[2], q[0]);",
        "CZ(q[1], q[2]);",
        "CH(q[0], q[2]);",
        "CP(0.7, q[2], q[1]);",
        "CRX(0.7, q[1], q[0]);",
        "CRY(0.7, q[0], q[2]);",
        "CRZ(0.7, q[2], q[1]);",
        "SWAP(q[0], q[2]);",
        "CCX(q[2], q[0], q[1]);",
        "CSWAP(q[1], q[2], q[0]);",
        // All of them in a row, so that a wrong phase of one gate reaches the next ones.
        "H(q); T(q[0]); CRX(0.3, q[0], q[1]); SX(q[2]); CP(1.1, q[1], q[2]); CH(q[2], q[0]); \
         CCX(q[0], q[1], q[2]); Sdg(q[1]); CRZ(-0.9, q[2], q[0]); CY(q[0], q[1]); P(2.5, q[2]); \
         CSWAP(q[0], q[1], q[2]); CRY(0.4, q[1], q[2]); Tdg(q[2]); CZ(q[0], q[2]); H(q); \
         U(-0.8, 2.9, 0.6, q);",
    ] {
        for input in 0..8 {
            let src = main_with(&format!("qreg q[3] = |{:03b}>; {}", input, gate));
            let res = Compiler::compile_with_stats(&src, false).expect("compiles");
            let branches = qclang_compiler::statevector::simulate(&res.ir).unwrap();
            let (_, state) = branches[0].remaining();
            let state: Vec<[f64; 2]> = state.iter().map(|a| [a.re, a.im]).collect();
            cases.push(serde_json::json!({ "gate": gate, "qasm": res.qasm, "state": state }));
        }
    }

    let mut python = Command::new(std::env::var_os("QCLANG_PYTHON").unwrap())
        .args(["-c", COMPARE])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = serde_json::to_vec(&cases).unwrap();
    python.stdin.take().unwrap().write_all(&input).unwrap();
    let out = python.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "208");
}

#[test]
fn ibm_fake_device_runs_transpiled_circuit() {
    if !qiskit_available(&[
        "qiskit",
        "qiskit_qasm3_import",
        "qiskit_ibm_runtime",
        "qiskit_aer",
    ]) {
        return;
    }
    let r = run(&bell_program(), Provider::IbmFake, 1000);
    assert_eq!(r.status, "DONE");
    assert!(r.job_id.is_some());
    // The device circuit uses IBM native gates, not h/cx.
    let ops = r.raw["transpiled"]["ops"].as_object().unwrap();
    assert!(
        !ops.contains_key("h") && !ops.contains_key("cx"),
        "{:?}",
        ops
    );
    // Noisy, but dominated by the correlated outcomes.
    let counts = r.counts.unwrap();
    let correlated = counts.get("00").unwrap_or(&0) + counts.get("11").unwrap_or(&0);
    assert!(correlated as f64 / 1000.0 > 0.8, "{:?}", counts);

    let r = run(&measured_if_program(), Provider::IbmFake, 1000);
    let right = *r.counts.unwrap().get("0101").unwrap_or(&0);
    assert!(right > 700, "{} of 1000", right);
}

// ------------------------------------------------------- files of the bridge

/// Runs `qclang run bell.qc --provider qiskit-sim` in `<scratch>/work`, with `<scratch>/temp` as
/// the folder for temporary files.
struct Bridge {
    work: PathBuf,
    temp: PathBuf,
    python: String,
}

impl Bridge {
    /// `None` without Python. Qiskit is not needed: then the bridge says that it is missing.
    fn new(name: &str) -> Option<Self> {
        let python = execution::python_command();
        let version = Command::new(&python).arg("--version").output();
        if !version.is_ok_and(|o| o.status.success()) {
            eprintln!("note: cannot start Python ('{python}'); skipping");
            return None;
        }
        let dir = scratch(name);
        let bridge = Self {
            work: dir.join("work"),
            temp: dir.join("temp"),
            python,
        };
        fs::create_dir(&bridge.work).unwrap();
        fs::create_dir(&bridge.temp).unwrap();
        fs::write(bridge.work.join("bell.qc"), bell_program()).unwrap();
        Some(bridge)
    }

    fn run(&self, provider: &str, vars: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_qclang"))
            .args(["run", "bell.qc", "--shots", "50", "--provider", provider])
            .current_dir(&self.work)
            .env("QCLANG_PYTHON", &self.python)
            .envs(["TMPDIR", "TEMP", "TMP"].map(|name| (name, &self.temp)))
            .env("NO_COLOR", "1")
            .envs(vars.iter().copied())
            .output()
            .unwrap()
    }

    fn files_in_temp(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.temp)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

/// The bridge got as far as Qiskit, which may or may not be installed.
fn assert_reached_qiskit(out: &Output) {
    let err = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        let counts = String::from_utf8_lossy(&out.stdout);
        assert!(counts.contains("qiskit-sim"), "{counts}{err}");
    } else {
        assert!(err.contains("Python package 'qiskit"), "{err}");
    }
    assert!(!err.contains("from another folder"), "{err}");
}

const OTHER_MODULE: &str = "raise SystemExit('a module from another folder')\n";

#[test]
fn the_bridge_ignores_modules_in_the_temporary_folder() {
    let Some(bridge) = Bridge::new("exec_modules_in_temp") else {
        return;
    };
    for name in ["json.py", "argparse.py", "qiskit.py"] {
        fs::write(bridge.temp.join(name), OTHER_MODULE).unwrap();
        assert_reached_qiskit(&bridge.run("qiskit-sim", &[]));
        assert_eq!(bridge.files_in_temp(), [name]);
        fs::remove_file(bridge.temp.join(name)).unwrap();
    }
}

#[test]
fn the_bridge_ignores_modules_in_the_working_directory() {
    let Some(bridge) = Bridge::new("exec_modules_in_work") else {
        return;
    };
    for name in ["json.py", "argparse.py", "qiskit.py"] {
        fs::write(bridge.work.join(name), OTHER_MODULE).unwrap();
        assert_reached_qiskit(&bridge.run("qiskit-sim", &[]));
        fs::remove_file(bridge.work.join(name)).unwrap();
    }
    assert!(bridge.files_in_temp().is_empty());
}

/// Older versions write the bridge to a file with this name.
#[test]
fn the_file_of_an_older_version_is_not_used() {
    let Some(bridge) = Bridge::new("exec_older_file") else {
        return;
    };
    let name = format!("qclang-qiskit-bridge-{}.py", env!("CARGO_PKG_VERSION"));
    let old = bridge.temp.join(&name);
    fs::write(&old, OTHER_MODULE).unwrap();
    assert_reached_qiskit(&bridge.run("qiskit-sim", &[]));
    assert_eq!(fs::read_to_string(&old).unwrap(), OTHER_MODULE);
    assert_eq!(bridge.files_in_temp(), [name.as_str()]);

    #[cfg(unix)]
    {
        let target = bridge.work.join("notes.txt");
        fs::write(&target, "my notes").unwrap();
        fs::remove_file(&old).unwrap();
        std::os::unix::fs::symlink(&target, &old).unwrap();
        assert_reached_qiskit(&bridge.run("qiskit-sim", &[]));
        assert_eq!(fs::read_to_string(&target).unwrap(), "my notes");
        assert_eq!(fs::read_link(&old).unwrap(), target);
        assert_eq!(bridge.files_in_temp(), [name]);
    }
}

#[test]
fn the_bridge_leaves_no_files_behind() {
    let Some(mut bridge) = Bridge::new("exec_no_files_left") else {
        return;
    };
    assert_reached_qiskit(&bridge.run("qiskit-sim", &[]));
    assert!(bridge.files_in_temp().is_empty());

    // Python starts, but fails before it reads the bridge.
    let out = bridge.run("qiskit-sim", &[("PYTHONHOME", "no-such-folder")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(bridge.files_in_temp().is_empty());

    // The bridge ends with an error of its own, with or without Qiskit.
    let source = main_with("qubit a = |0>; H(a);");
    fs::write(bridge.work.join("bell.qc"), source).unwrap();
    let out = bridge.run("qiskit-sim", &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("error: cannot run on qiskit-sim: "));
    assert!(bridge.files_in_temp().is_empty());

    bridge.python = "definitely-not-a-python-interpreter".to_string();
    assert_eq!(bridge.run("qiskit-sim", &[]).status.code(), Some(1));
    assert!(bridge.files_in_temp().is_empty());
}
