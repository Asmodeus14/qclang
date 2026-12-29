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
//! Credentials are never handled by QCLang: they come from a saved Qiskit
//! account or the `QISKIT_IBM_TOKEN` / `QISKIT_IBM_INSTANCE` environment
//! variables, read by the Qiskit SDK itself.
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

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

/// Run OpenQASM 3 `qasm` (for `Local`, `module` is executed directly).
pub fn execute(
    qasm: &str,
    module: &crate::qir::QirModule,
    request: &RunRequest,
) -> Result<ExecutionResult, String> {
    if request.shots == 0 {
        return Err("shots must be at least 1".to_string());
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

fn bridge_path() -> Result<PathBuf, String> {
    let path = std::env::temp_dir().join(format!("qclang-qiskit-bridge-{}.py", crate::VERSION));
    let up_to_date = std::fs::read_to_string(&path)
        .map(|s| s == BRIDGE_SOURCE)
        .unwrap_or(false);
    if !up_to_date {
        std::fs::write(&path, BRIDGE_SOURCE).map_err(|e| {
            format!(
                "cannot write the Qiskit bridge to {}: {}",
                path.display(),
                e
            )
        })?;
    }
    Ok(path)
}

/// Run the bridge with `args`, feeding `stdin`; stderr (progress) is passed
/// through to the user, the last stdout line is parsed as JSON.
fn run_bridge(args: &[String], stdin: Option<&str>) -> Result<serde_json::Value, String> {
    let python = python_command();
    let script = bridge_path()?;
    let mut child = Command::new(&python)
        .arg(&script)
        .args(args)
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
    if let Some(mut handle) = child.stdin.take() {
        handle
            .write_all(stdin.unwrap_or("").as_bytes())
            .map_err(|e| format!("cannot send the circuit to the Qiskit bridge: {}", e))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Qiskit bridge failed: {}", e))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let last = stdout
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    let value: serde_json::Value = serde_json::from_str(last).map_err(|_| {
        format!(
            "unexpected output from the Qiskit bridge (exit status {}): {}",
            output.status,
            stdout.trim()
        )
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
    fn parses_bridge_json() {
        let v = serde_json::json!({"provider": "ibm", "backend": "ibm_x", "job_id": "abc",
                                   "status": "DONE", "shots": 10, "counts": {"00": 6, "11": 4}});
        let r = parse_result(v).unwrap();
        assert_eq!(r.job_id.as_deref(), Some("abc"));
        assert_eq!(r.counts.unwrap()["11"], 4);
    }
}
