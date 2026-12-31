//! Execution providers: running a compiled circuit somewhere.
//!
//! Compiling and executing are separate. The compiler produces OpenQASM; a
//! *provider* takes that text and runs it:
//!
//! | Provider | Where it runs | Needs |
//! |---|---|---|
//! | `local` | built-in statevector simulator ([`crate::simulator`]) | nothing |
//! | `qiskit-sim` | Qiskit's ideal `StatevectorSampler`, locally | Python + `qiskit` + `qiskit-qasm3-import` |
//! | `ibm-fake` | local noisy simulation of a real IBM device model | the same + `qiskit-ibm-runtime` + `qiskit-aer` |
//! | `ibm` | **real IBM Quantum hardware** via Qiskit Runtime | `qiskit-sim`'s packages + `qiskit-ibm-runtime` + an IBM Quantum account |
//!
//! The Qiskit-based providers go through a small Python bridge
//! (`qiskit_bridge.py`, embedded in the binary). The bridge transpiles the
//! circuit to the target device's native gates and qubit layout, submits it
//! with the Sampler primitive and returns measurement counts as JSON.
//! Credentials come from a saved Qiskit account or the environment variable
//! `QISKIT_IBM_TOKEN`; `QISKIT_IBM_INSTANCE` chooses the instance for both. They
//! are never on a command line. The bridge prints no API key, and hides the CRN
//! of the instance in the messages of IBM's SDK.
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tempfile::TempDir;

const BRIDGE_SOURCE: &str = include_str!("qiskit_bridge.py");

/// Where a circuit is executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Local,
    QiskitSim,
    IbmFake,
    Ibm,
}

impl Provider {
    pub fn name(&self) -> &'static str {
        match self {
            Provider::Local => "local",
            Provider::QiskitSim => "qiskit-sim",
            Provider::IbmFake => "ibm-fake",
            Provider::Ibm => "ibm",
        }
    }

    /// Does this provider run on real quantum hardware?
    pub fn is_hardware(&self) -> bool {
        *self == Provider::Ibm
    }
}

impl std::str::FromStr for Provider {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "local" => Ok(Provider::Local),
            "qiskit-sim" => Ok(Provider::QiskitSim),
            "ibm-fake" => Ok(Provider::IbmFake),
            "ibm" => Ok(Provider::Ibm),
            other => Err(format!(
                "unknown provider '{}' (expected local, qiskit-sim, ibm-fake or ibm)",
                other
            )),
        }
    }
}

/// Parameters of one execution request.
#[derive(Debug, Clone)]
pub struct RunRequest {
    pub provider: Provider,
    /// Device name, as listed by `qclang backends`. `None` picks a default:
    /// the least busy device for `ibm`, `FakeBrisbane` for `ibm-fake`.
    pub backend: Option<String>,
    pub shots: usize,
    /// Qiskit transpiler optimization level (0-3) for device providers.
    pub optimization_level: u8,
    /// Return right after submission instead of waiting for results (`ibm`).
    pub wait: bool,
    /// Stop waiting after this many seconds (0 = no limit). The job keeps running.
    pub timeout_secs: u64,
    /// The service cancels the job after this many seconds on the quantum computer (`ibm`).
    pub max_execution_secs: Option<usize>,
}

/// Outcome of an execution request.
#[derive(Debug, Clone, PartialEq)]
pub struct ExecutionResult {
    pub provider: String,
    pub backend: String,
    pub job_id: Option<String>,
    /// `DONE`, `SUBMITTED`, `QUEUED`, `RUNNING`, `ERROR`, `CANCELLED`, ...
    pub status: String,
    pub shots: Option<usize>,
    /// Bit string of all registers (the first bit is rightmost, as in Qiskit) -> number of shots.
    pub counts: Option<BTreeMap<String, usize>>,
    /// Raw JSON from the provider (includes transpiled depth/ops for devices).
    pub raw: serde_json::Value,
}

impl ExecutionResult {
    /// The job ended, and there will be no counts.
    pub fn failed(&self) -> bool {
        matches!(self.status.as_str(), "ERROR" | "CANCELLED")
    }

    /// Why the job failed, in the words of the provider.
    pub fn error_message(&self) -> Option<&str> {
        self.raw["error_message"].as_str()
    }
}

/// Run OpenQASM 3 `qasm` (for `Local`, `module` is executed directly).
pub fn execute(
    qasm: &str,
    module: &crate::qir::QirModule,
    request: &RunRequest,
) -> Result<ExecutionResult, String> {
    if request.shots == 0 {
        return Err("shots must be at least 1".to_string());
    }
    if request.max_execution_secs.is_some() && !request.provider.is_hardware() {
        return Err("only hardware has a maximum execution time".to_string());
    }
    if request.provider == Provider::Local {
        let counts = crate::simulator::sample(module, request.shots)?;
        return Ok(ExecutionResult {
            provider: "local".to_string(),
            backend: "qclang-statevector".to_string(),
            job_id: None,
            status: "DONE".to_string(),
            shots: Some(request.shots),
            counts: Some(counts.clone()),
            raw: serde_json::json!({ "provider": "local", "counts": counts }),
        });
    }

    let mut args: Vec<String> = vec![
        "submit".into(),
        "--target".into(),
        request.provider.name().into(),
        "--shots".into(),
        request.shots.to_string(),
        "--optimization-level".into(),
        request.optimization_level.min(3).to_string(),
    ];
    if let Some(backend) = &request.backend {
        args.push("--backend".into());
        args.push(backend.clone());
    }
    if !request.wait {
        args.push("--no-wait".into());
    }
    if request.timeout_secs > 0 {
        args.push("--timeout".into());
        args.push(request.timeout_secs.to_string());
    }
    if let Some(seconds) = request.max_execution_secs {
        args.push("--max-execution-time".into());
        args.push(seconds.to_string());
    }
    parse_result(run_bridge(&args, Some(qasm))?)
}

/// Fetch the status (and counts, once finished) of an IBM Quantum job.
pub fn job_status(job_id: &str) -> Result<ExecutionResult, String> {
    parse_result(run_bridge(
        &["job".into(), "--job-id".into(), job_id.into()],
        None,
    )?)
}

/// List backends available to a provider (as JSON objects).
pub fn list_backends(provider: Provider) -> Result<Vec<serde_json::Value>, String> {
    if provider == Provider::Local {
        return Ok(vec![
            serde_json::json!({"name": "qclang-statevector", "qubits": null, "simulator": true}),
        ]);
    }
    let value = run_bridge(
        &["backends".into(), "--target".into(), provider.name().into()],
        None,
    )?;
    Ok(value["backends"].as_array().cloned().unwrap_or_default())
}

/// Report the Python environment: interpreter, Qiskit packages, credentials.
pub fn doctor() -> Result<serde_json::Value, String> {
    run_bridge(&["doctor".into()], None)
}

/// The Python interpreter to use: `$QCLANG_PYTHON`, else `python3`/`python`.
pub fn python_command() -> String {
    if let Ok(p) = std::env::var("QCLANG_PYTHON") {
        if !p.trim().is_empty() {
            return p;
        }
    }
    if cfg!(windows) {
        "python".to_string()
    } else {
        "python3".to_string()
    }
}

/// A new folder for temporary files, with a random name, that only this user can open. It is
/// removed when the value goes out of scope, so also after an error.
pub(crate) fn private_dir() -> io::Result<TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("qclang-").rand_bytes(16);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.tempdir()
}

/// Write a file that does not exist yet, and that only this user can read.
pub(crate) fn write_new(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(contents)
}

/// Write the bridge to a folder of its own. It exists as long as the returned folder.
fn write_bridge() -> io::Result<(TempDir, PathBuf)> {
    let dir = private_dir()?;
    let path = dir.path().join("qiskit_bridge.py");
    write_new(&path, BRIDGE_SOURCE.as_bytes())?;
    Ok((dir, path))
}

/// Run the bridge with `args`, feeding `stdin`; stderr (progress) is passed
/// through to the user, the last stdout line is parsed as JSON.
fn run_bridge(args: &[String], stdin: Option<&str>) -> Result<serde_json::Value, String> {
    let python = python_command();
    // `_dir` must live until Python has ended.
    let (_dir, script) = write_bridge().map_err(|e| {
        format!(
            "cannot write the Qiskit bridge to a folder in {}: {}",
            std::env::temp_dir().display(),
            e
        )
    })?;
    let mut child = Command::new(&python)
        .arg(&script)
        .args(args)
        // The bridge needs only installed packages, so Python (3.11 or newer) leaves the folder of
        // the script out of its search path. Virtual environments and `pip install --user` work.
        .env("PYTHONSAFEPATH", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|e| {
            format!(
                "cannot start Python ('{}'): {}. Install Python 3 with the Qiskit packages, or set QCLANG_PYTHON to your interpreter",
                python, e
            )
        })?;
    let sent = match child.stdin.take() {
        Some(mut handle) => handle.write_all(stdin.unwrap_or("").as_bytes()),
        None => Ok(()),
    };
    // Also after a failed write: Python may have ended early, and then its output says why.
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Qiskit bridge failed: {}", e))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let last = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    let value: serde_json::Value = serde_json::from_str(last).map_err(|_| match sent {
        Err(e) => format!("cannot send the circuit to the Qiskit bridge: {}", e),
        Ok(()) => format!(
            "unexpected output from the Qiskit bridge (exit status {}): {}",
            output.status,
            stdout.trim()
        ),
    })?;
    if let Some(err) = value.get("error").and_then(|e| e.as_str()) {
        return Err(err.to_string());
    }
    Ok(value)
}

fn parse_result(value: serde_json::Value) -> Result<ExecutionResult, String> {
    let s = |k: &str| value.get(k).and_then(|v| v.as_str()).map(String::from);
    let counts = value.get("counts").and_then(|c| c.as_object()).map(|m| {
        m.iter()
            .map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0) as usize))
            .collect::<BTreeMap<_, _>>()
    });
    Ok(ExecutionResult {
        provider: s("provider").unwrap_or_default(),
        backend: s("backend").unwrap_or_default(),
        job_id: s("job_id"),
        status: s("status").unwrap_or_else(|| "UNKNOWN".to_string()),
        shots: value
            .get("shots")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize),
        counts,
        raw: value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_names_round_trip() {
        for p in [
            Provider::Local,
            Provider::QiskitSim,
            Provider::IbmFake,
            Provider::Ibm,
        ] {
            assert_eq!(p.name().parse::<Provider>().unwrap(), p);
        }
        assert!("aws".parse::<Provider>().is_err());
        assert!(Provider::Ibm.is_hardware() && !Provider::IbmFake.is_hardware());
    }

    #[test]
    fn the_bridge_has_a_new_folder_for_each_run() {
        let (first, script) = write_bridge().unwrap();
        let (second, _) = write_bridge().unwrap();
        assert_ne!(first.path(), second.path());
        assert_eq!(script.parent(), Some(first.path()));
        assert_eq!(std::fs::read_dir(first.path()).unwrap().count(), 1);
        assert_eq!(std::fs::read_to_string(&script).unwrap(), BRIDGE_SOURCE);
        // A file that is there already is never written to.
        let again = write_new(&script, b"x").unwrap_err();
        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(first.path()), 0o700);
            assert_eq!(mode(&script), 0o600);
        }
    }

    #[test]
    fn the_folder_of_the_bridge_is_removed_at_the_end() {
        let (dir, script) = write_bridge().unwrap();
        drop(dir);
        assert!(!script.parent().unwrap().exists());

        let mut path = PathBuf::new();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (_dir, script) = write_bridge().unwrap();
            path = script;
            std::panic::resume_unwind(Box::new("stop here"));
        }));
        assert!(result.is_err() && path.is_absolute());
        assert!(!path.parent().unwrap().exists());
    }

    #[test]
    fn parses_bridge_json() {
        let v = serde_json::json!({"provider": "ibm", "backend": "ibm_x", "job_id": "abc",
                                   "status": "DONE", "shots": 10, "counts": {"00": 6, "11": 4}});
        let r = parse_result(v).unwrap();
        assert_eq!(r.job_id.as_deref(), Some("abc"));
        assert_eq!(r.counts.unwrap()["11"], 4);
    }
}
