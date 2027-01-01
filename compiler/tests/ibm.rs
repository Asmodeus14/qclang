//! `--provider ibm` with a stand-in for IBM's SDK (`ibm_mock/runtime`), so nothing here contacts IBM.
//!
//! Most tests need only Python: `ibm_mock/qiskit` stands in for Qiskit too. The others use the real
//! packages of `QCLANG_PYTHON`, and are skipped without it.
mod common;
use common::{file_link, folder_link, main_with};
use qclang_compiler::execution::{self, Provider, RunRequest};
use qclang_compiler::Compiler;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

const CRN: &str =
    "crn:v1:bluemix:public:quantum-computing:us-east:a/0123456789abcdef:my-instance::";
const TOKEN: &str = "made-up-key-for-tests-0123456789abcdefghijk";

/// A program for the mock: two qubits, two results.
fn bell() -> String {
    main_with("qubit a = |0>; qubit b = |0>; H(a); CNOT(a, b); let x: cbit = measure(a); let y: cbit = measure(b);")
}

/// Which stand-ins Python finds before its own packages.
#[derive(Clone, Copy, PartialEq)]
enum Mock {
    /// Only IBM's SDK: the circuits are real ones.
    Runtime,
    RuntimeAndQiskit,
    /// The real SDK, for what it does without a network.
    Nothing,
}

struct Ibm {
    dir: PathBuf,
    mock: Mock,
    scenario: &'static str,
    vars: Vec<(&'static str, &'static str)>,
}

impl Ibm {
    /// `None` without Python.
    fn new(name: &str, mock: Mock) -> Option<Self> {
        let python = execution::python_command();
        let version = Command::new(&python).arg("--version").output();
        if !version.is_ok_and(|o| o.status.success()) {
            assert!(
                std::env::var_os("GITHUB_ACTIONS").is_none(),
                "these tests must not be skipped in CI"
            );
            eprintln!("note: cannot start Python ('{python}'); skipping");
            return None;
        }
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("home")).unwrap();
        fs::write(dir.join("p.qc"), bell()).unwrap();
        Some(Self {
            dir,
            mock,
            scenario: "done",
            vars: Vec::new(),
        })
    }

    fn python_path(&self) -> std::ffi::OsString {
        let mocks = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ibm_mock");
        let folders = match self.mock {
            Mock::Runtime => vec![mocks.join("runtime")],
            Mock::RuntimeAndQiskit => vec![mocks.join("runtime"), mocks.join("qiskit")],
            Mock::Nothing => vec![],
        };
        std::env::join_paths(folders).unwrap()
    }

    /// Neither the credentials nor the saved account of whoever runs the tests are used.
    fn isolate(&self, command: &mut Command) {
        for name in ["TOKEN", "INSTANCE", "CHANNEL", "URL"] {
            command.env_remove(format!("QISKIT_IBM_{name}"));
        }
        let _ = fs::remove_file(self.dir.join("calls"));
        command
            .current_dir(&self.dir)
            .env("HOME", self.dir.join("home"))
            .env("USERPROFILE", self.dir.join("home"))
            .env("PYTHONPATH", self.python_path())
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("MOCK_IBM", self.scenario)
            .env("MOCK_IBM_CALLS", self.dir.join("calls"))
            .env("NO_COLOR", "1")
            .envs(self.vars.iter().copied());
    }

    fn qclang(&self, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_qclang"));
        self.isolate(&mut command);
        command.args(args).output().unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        self.qclang(&[&["run", "p.qc", "--provider", "ibm"], args].concat())
    }

    /// The calls of the mock, in order.
    fn calls(&self) -> Vec<serde_json::Value> {
        let lines = fs::read_to_string(self.dir.join("calls")).unwrap_or_default();
        lines
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// The arguments of the only call of this kind.
    fn call(&self, name: &str) -> serde_json::Value {
        let mut calls = self.calls();
        calls.retain(|c| c["call"] == name);
        assert_eq!(calls.len(), 1, "{name}: {calls:?}");
        calls.remove(0)
    }

    fn saved(&self) -> String {
        fs::read_to_string(self.dir.join("p.counts.json")).unwrap()
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n")
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n")
}

fn has_packages(packages: &[&str]) -> bool {
    // Python needs some seconds to import them all.
    static REPORT: OnceLock<Option<serde_json::Value>> = OnceLock::new();
    let report = REPORT.get_or_init(|| {
        std::env::var_os("QCLANG_PYTHON")?;
        execution::doctor().ok()
    });
    let found = report
        .as_ref()
        .is_some_and(|r| packages.iter().all(|p| r[*p].is_string()));
    if !found {
        eprintln!("note: {packages:?} not in QCLANG_PYTHON; skipping");
    }
    found
}

const REAL_QISKIT: &[&str] = &["qiskit", "qiskit_qasm3_import"];

// ------------------------------------------------------------- the account

#[test]
fn the_instance_of_the_environment_is_used_with_every_account() {
    let Some(mut ibm) = Ibm::new("ibm_instance", Mock::RuntimeAndQiskit) else {
        return;
    };
    let saved = [("QISKIT_IBM_INSTANCE", "my-instance")];
    let token = [("QISKIT_IBM_TOKEN", TOKEN), saved[0]];
    let empty = [("QISKIT_IBM_INSTANCE", "")];
    for (vars, instance) in [
        (&saved[..], Some("my-instance")),
        (&token, Some("my-instance")),
        (&token[..1], None),
        // The instance of the saved account counts.
        (&empty, None),
        (&[], None),
    ] {
        ibm.vars = vars.to_vec();
        for args in [
            &["run", "p.qc", "--provider", "ibm"][..],
            &["job", "mock-job-1"],
        ] {
            let o = ibm.qclang(args);
            assert!(o.status.success(), "{}", err(&o));
            let call = ibm.call("service");
            assert_eq!(call["instance"].as_str(), instance, "{vars:?}");
            let with_token = vars.contains(&token[0]);
            assert_eq!(call["token"].as_str(), with_token.then_some(TOKEN));
            assert_eq!(
                call["channel"].as_str(),
                with_token.then_some("ibm_quantum_platform")
            );
        }
    }
}

const NO_ACCOUNT: &str = "Unable to find account. Please make sure an account with the channel name 'ibm_quantum_platform' is saved.";

#[test]
fn missing_credentials_are_an_error_with_a_way_out() {
    let mut mocks = vec![Mock::RuntimeAndQiskit];
    // The SDK itself finds no account in the empty home folder, and stops before it uses the network.
    if has_packages(&[REAL_QISKIT, &["qiskit_ibm_runtime"]].concat()) {
        mocks.push(Mock::Nothing);
    }
    for mock in mocks {
        let Some(mut ibm) = Ibm::new("ibm_no_account", mock) else {
            return;
        };
        ibm.scenario = "no account";
        for (args, start) in [
            (
                &["run", "p.qc", "--provider", "ibm"][..],
                "cannot run on ibm",
            ),
            (&["job", "x"], "cannot look up job x"),
            (
                &["backends", "--provider", "ibm"],
                "cannot list the devices",
            ),
        ] {
            let o = ibm.qclang(args);
            assert_eq!(o.status.code(), Some(1));
            let text = err(&o);
            let start = format!("error: {start}: Could not connect to IBM Quantum: ");
            assert!(text.contains(&start), "{text}");
            assert!(text.contains(NO_ACCOUNT), "{text}");
            assert!(text.contains("set QISKIT_IBM_TOKEN"), "{text}");
            assert!(!text.contains("Traceback"), "{text}");
        }
        assert!(!ibm.dir.join("p.counts.json").exists());
    }
}

// ------------------------------------------------------------------ secrets

#[test]
fn keys_and_crns_are_hidden_in_errors_and_log_messages() {
    let Some(mut ibm) = Ibm::new("ibm_secrets", Mock::RuntimeAndQiskit) else {
        return;
    };
    ibm.scenario = "wrong instance";
    ibm.vars = vec![("QISKIT_IBM_TOKEN", TOKEN), ("QISKIT_IBM_INSTANCE", CRN)];
    let o = ibm.run(&[]);
    assert_eq!(o.status.code(), Some(1));
    // The mock got the real values, and put them into two log messages and an error.
    assert_eq!(ibm.call("service")["instance"], CRN);
    let text = err(&o);
    for expected in [
        "Invalid instance crn:***\n",
        "{'Service-CRN': 'crn:***', 'Authorization': 'apikey ***'}\n",
        "does not have access to the instance crn:***. To use this instance",
        "available. [***]",
    ] {
        assert!(text.contains(expected), "{expected}\n---\n{text}");
    }
    for secret in [TOKEN, "bluemix", "0123456789abcdef", "my-instance"] {
        assert!(!format!("{text}{}", out(&o)).contains(secret), "{text}");
    }
}

// --------------------------------------------------------- the end of a job

const NOT_READY: &str = "The result is not ready yet. Get it later with `qclang job mock-job-1`";

#[test]
fn a_job_without_a_result_says_why() {
    let Some(mut ibm) = Ibm::new("ibm_failed", Mock::RuntimeAndQiskit) else {
        return;
    };
    for (scenario, error) in [
        (
            "failed",
            "ERROR: Job mock-job-1 has failed:\nError code 6073; too many branches for crn:***.\n",
        ),
        ("no reason", "ERROR: no reason was given\n"),
        ("cancelled", "CANCELLED\n"),
    ] {
        ibm.scenario = scenario;
        for o in [ibm.run(&[]), ibm.qclang(&["job", "mock-job-1"])] {
            assert_eq!(o.status.code(), Some(1), "{scenario}");
            let text = err(&o);
            let expected = format!("error: the job ended with status {error}");
            assert!(text.ends_with(&expected), "{text}");
            assert!(!text.contains("not ready"), "{text}");
        }
        assert!(!ibm.saved().contains("0123456789abcdef"), "{}", ibm.saved());
    }
}

#[test]
fn a_job_that_still_runs_says_how_to_get_the_result() {
    let Some(mut ibm) = Ibm::new("ibm_queued", Mock::RuntimeAndQiskit) else {
        return;
    };
    ibm.scenario = "queued";
    for o in [ibm.run(&["--no-wait"]), ibm.qclang(&["job", "mock-job-1"])] {
        assert!(o.status.success(), "{}", err(&o));
        assert!(err(&o).contains(NOT_READY), "{}", err(&o));
    }

    ibm.scenario = "done";
    for o in [ibm.run(&[]), ibm.qclang(&["job", "mock-job-1"])] {
        assert!(o.status.success(), "{}", err(&o));
        assert!(!err(&o).contains("not ready"), "{}", err(&o));
        assert!(out(&o).contains("0.600"), "{}", out(&o));
    }
}

#[test]
fn a_lost_connection_does_not_lose_the_job() {
    let Some(mut ibm) = Ibm::new("ibm_offline", Mock::RuntimeAndQiskit) else {
        return;
    };
    for (scenario, reason) in [
        (
            "offline",
            "ConnectionError: no route to https://example.invalid/crn:***",
        ),
        ("no result", "TimeoutError: the server did not answer"),
    ] {
        ibm.scenario = scenario;
        let o = ibm.run(&[]);
        assert_eq!(o.status.code(), Some(1));
        let expected = format!(
            "error: cannot run on ibm: Job mock-job-1 was submitted, but its result could not be fetched: {reason}. \
             This does not cancel the job. Get the result later with `qclang job mock-job-1`\n"
        );
        assert!(err(&o).ends_with(&expected), "{}", err(&o));
    }
}

/// A job can cost QPU time, so nothing is submitted if its result cannot be saved.
#[test]
fn a_linked_file_for_the_result_is_noticed_before_the_job() {
    let Some(ibm) = Ibm::new("ibm_link", Mock::RuntimeAndQiskit) else {
        return;
    };
    let outside = ibm.dir.join("home").join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("mine.txt"), "mine").unwrap();
    let link = ibm.dir.join("p.counts.json");
    let refused = |args: &[&str]| {
        let o = ibm.run(args);
        assert_eq!(o.status.code(), Some(1));
        let text = err(&o);
        let expected = "error: `p.counts.json` is a link\n  \
                        = hint: remove it. The output would go to the file that it leads to\n";
        assert!(text.ends_with(expected), "{text}");
        assert!(!text.contains("Submitting"), "{text}");
        assert_eq!(ibm.calls(), [] as [serde_json::Value; 0]);
        let names = fs::read_dir(&outside).unwrap();
        let names: Vec<_> = names.map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, ["mine.txt"]);
        let mine = fs::read_to_string(outside.join("mine.txt")).unwrap();
        assert_eq!(mine, "mine");
    };
    // On Windows, everybody can make a link to a folder, but not one to a file.
    folder_link(&outside, &link);
    refused(&[]);
    refused(&["--no-wait"]);
    fs::remove_dir(&link)
        .or_else(|_| fs::remove_file(&link))
        .unwrap();
    for to in ["mine.txt", "missing.txt"] {
        if file_link(&outside.join(to), &link) {
            refused(&[]);
            fs::remove_file(&link).unwrap();
        }
    }

    // The `.qasm` file is written first, into the same folder. If that fails, there is no job.
    fs::remove_file(ibm.dir.join("p.qasm")).unwrap();
    fs::create_dir(ibm.dir.join("p.qasm")).unwrap();
    let o = ibm.run(&[]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("error: cannot write `p.qasm`: "));
    assert_eq!(ibm.calls(), [] as [serde_json::Value; 0]);
    fs::remove_dir(ibm.dir.join("p.qasm")).unwrap();

    // Without any of this, the same command submits the job and saves the result.
    let o = ibm.run(&[]);
    assert!(o.status.success(), "{}", err(&o));
    ibm.call("run");
    assert!(ibm.saved().contains("mock-job-1"), "{}", ibm.saved());
}

#[test]
fn the_limit_for_the_qpu_time_reaches_the_sampler() {
    let Some(ibm) = Ibm::new("ibm_max_execution_time", Mock::RuntimeAndQiskit) else {
        return;
    };
    for (args, limit) in [
        (&["--max-execution-time", "90"][..], Some(90)),
        (
            &["--no-wait", "--shots=5", "--max-execution-time=1"],
            Some(1),
        ),
        (&["--timeout", "90"], None),
        (&[], None),
    ] {
        let o = ibm.run(args);
        assert!(o.status.success(), "{}", err(&o));
        assert_eq!(ibm.call("run")["max_execution_time"].as_u64(), limit);
    }
}

/// The command line rejects this earlier. For other callers of the library, it is no silent no-op.
#[test]
fn a_limit_for_the_qpu_time_needs_hardware() {
    let program = Compiler::compile_with_stats(&bell(), false).unwrap();
    for provider in [Provider::Local, Provider::QiskitSim, Provider::IbmFake] {
        let request = RunRequest {
            provider,
            backend: None,
            shots: 10,
            optimization_level: 1,
            wait: true,
            timeout_secs: 0,
            max_execution_secs: Some(60),
        };
        let error = execution::execute(&program.qasm, &program.ir, &request).unwrap_err();
        assert_eq!(error, "only hardware has a maximum execution time");
    }
}

// ---------------------------------------------------- what the devices reject

const HEAD: &str = "qreg q[3] = |000>; H(q[0]); H(q[1]);
    let a: cbit = measure(q[0]); let b: cbit = measure(q[1]);";
const NESTED: &str = "an `if` inside another `if` (an `else if` on a measurement counts as one)";
const MEASURED: &str = "a measurement inside an `if`";

/// Programs with an `if` on a measurement, and what IBM's devices do not support in them.
fn programs_with_if() -> Vec<(String, Option<String>)> {
    [
        ("if (a == 1) { X(q[2]); } if (b == 1) { Z(q[2]); } else { H(q[2]); } let c: cbit = measure(q[2]);", None),
        ("if (a == 1) { if (b == 1) { X(q[2]); } } let c: cbit = measure(q[2]);", Some(NESTED.to_string())),
        ("if (a == 1) { X(q[2]); } else if (b == 1) { Z(q[2]); } let c: cbit = measure(q[2]);", Some(NESTED.to_string())),
        ("if (a == 1) { X(q[2]); } else { let c: cbit = measure(q[2]); }", Some(MEASURED.to_string())),
        (
            "if (a == 1) { if (b == 1) { let c: cbit = measure(q[2]); } }",
            Some(format!(
                "an `if` inside another `if` and {MEASURED}{}",
                &NESTED["an `if` inside another `if`".len()..]
            )),
        ),
    ]
    .map(|(body, problem)| (main_with(&format!("{HEAD} {body}")), problem))
    .to_vec()
}

#[test]
fn circuits_that_the_devices_reject_are_not_submitted() {
    let mut mocks = vec![Mock::RuntimeAndQiskit];
    if has_packages(REAL_QISKIT) {
        mocks.push(Mock::Runtime);
    }
    for mock in mocks {
        let Some(ibm) = Ibm::new("ibm_limits", mock) else {
            return;
        };
        for (source, problem) in programs_with_if() {
            fs::write(ibm.dir.join("p.qc"), &source).unwrap();
            let Some(problem) = problem else {
                // The device of the mock is only good enough for the Qiskit of the mock.
                if mock == Mock::RuntimeAndQiskit {
                    let o = ibm.run(&[]);
                    assert!(o.status.success(), "{}", err(&o));
                    assert_eq!(ibm.call("run")["device"], "ibm_mock");
                }
                continue;
            };
            let o = ibm.run(&[]);
            assert_eq!(o.status.code(), Some(1), "{source}");
            let expected = format!(
                "error: cannot run on ibm: The circuit has {problem}, which IBM's devices do not support. \
                 Nothing was submitted. `--provider local` and `--provider ibm-fake` can run it\n"
            );
            assert!(err(&o).ends_with(&expected), "{}", err(&o));
            // Not even a connection.
            assert!(ibm.calls().is_empty(), "{:?}", ibm.calls());
        }
    }
}

/// QCLang has no `reset`, so this one goes to the bridge directly.
#[test]
fn a_reset_inside_an_if_is_not_submitted() {
    let mut mocks = vec![Mock::RuntimeAndQiskit];
    if has_packages(REAL_QISKIT) {
        mocks.push(Mock::Runtime);
    }
    for mock in mocks {
        let Some(ibm) = Ibm::new("ibm_reset", mock) else {
            return;
        };
        let bridge = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/execution/qiskit_bridge.py");
        let mut command = Command::new(execution::python_command());
        ibm.isolate(&mut command);
        let mut child = command
            .arg(bridge)
            .args(["submit", "--target", "ibm"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let qasm =
            "OPENQASM 3.0;\ninclude \"stdgates.inc\";\nqubit[2] q;\nbit[1] c;\nreset q[1];\n\
                    c[0] = measure q[0];\nif (c[0] == true) {\n  reset q[1];\n}\n";
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(qasm.as_bytes()).unwrap();
        drop(stdin);
        let o = child.wait_with_output().unwrap();
        assert_eq!(o.status.code(), Some(1), "{}", err(&o));
        let answer: serde_json::Value = serde_json::from_str(out(&o).trim()).unwrap();
        let error = answer["error"].as_str().unwrap();
        let expected = "The circuit has a reset inside an `if`, which";
        assert!(error.starts_with(expected), "{error}");
        assert!(ibm.calls().is_empty());
    }
}

#[test]
fn the_simulators_accept_what_the_devices_reject() {
    let Some(ibm) = Ibm::new("ibm_limits_simulators", Mock::Nothing) else {
        return;
    };
    let run = |source: &str, provider: &str| {
        fs::write(ibm.dir.join("p.qc"), source).unwrap();
        let o = ibm.qclang(&["run", "p.qc", "--provider", provider, "--shots", "20"]);
        assert!(o.status.success(), "{provider}: {}\n{source}", err(&o));
    };
    let programs = programs_with_if();
    for (source, _) in &programs {
        run(source, "local");
    }
    if has_packages(&[REAL_QISKIT, &["qiskit_ibm_runtime", "qiskit_aer"]].concat()) {
        // The last one has both: an `if` inside another, and a measurement in there.
        run(&programs.last().unwrap().0, "ibm-fake");
    }
}
