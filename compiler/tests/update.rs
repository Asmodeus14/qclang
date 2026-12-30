//! `qclang update` with the real program. None of these tests uses the network.
use std::fs;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;

/// Held while a copy of the program is written, and while a program is started.
///
/// The tests are threads of one process. On Linux, a program that is just starting still has all
/// files that this process had open, also a copy that another test was writing. Until it has
/// closed them, that copy cannot be started: "Text file busy".
static COPY_OR_START: Mutex<()> = Mutex::new(());

/// A copy of the program in a fresh directory, and the files that pip writes next to it.
fn program_in(name: &str, program: &str, record: Option<(&str, &str)>) -> (PathBuf, PathBuf) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    let program = dir.join(format!("{program}{}", std::env::consts::EXE_SUFFIX));
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    let copied = {
        let _alone = COPY_OR_START.lock().unwrap();
        fs::copy(env!("CARGO_BIN_EXE_qclang"), &program)
    };
    copied.unwrap();
    if let Some((packages, path)) = record {
        let metadata = dir.join(packages).join("qclang-0.4.0.dist-info");
        fs::create_dir_all(&metadata).unwrap();
        let line = format!("{path}{},sha256=x,1\n", std::env::consts::EXE_SUFFIX);
        fs::write(metadata.join("RECORD"), line).unwrap();
    }
    (dir, program)
}

/// Run `qclang update`. All connections go to a proxy that never answers; says if there were any.
fn update(program: &Path, args: &[&str]) -> (Output, bool) {
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let address = format!("http://{}", proxy.local_addr().unwrap());
    let mut command = Command::new(program);
    command
        .arg("update")
        .args(args)
        .env("NO_COLOR", "1")
        .envs(["HTTPS_PROXY", "https_proxy", "ALL_PROXY"].map(|name| (name, &address)))
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let started = {
        let _alone = COPY_OR_START.lock().unwrap();
        command.spawn()
    };
    let mut child = started.unwrap();
    let mut connected = false;
    while child.try_wait().unwrap().is_none() {
        match proxy.accept() {
            // Closing the connection ends the attempt.
            Ok(_) => connected = true,
            Err(e) => assert_eq!(e.kind(), ErrorKind::WouldBlock),
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    connected |= proxy.accept().is_ok();
    (child.wait_with_output().unwrap(), connected)
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

#[test]
fn a_program_from_pip_is_left_to_pip() {
    let layouts = [
        (
            "update_pip_windows",
            "Scripts/qclang",
            "Lib/site-packages",
            "../../Scripts/qclang",
        ),
        (
            "update_pip_user",
            "Scripts/qclang",
            "site-packages",
            "../Scripts/qclang",
        ),
        (
            "update_pip_unix",
            "bin/qclang",
            "lib/python3.12/site-packages",
            "../../../bin/qclang",
        ),
    ];
    for (name, program, packages, record) in layouts {
        let (_, program) = program_in(name, program, Some((packages, record)));
        let before = fs::read(&program).unwrap();
        for args in [
            &["--latest"][..],
            &["--tag", "v0.3.0", "--force"],
            &["-q"],
            &[],
        ] {
            let (o, connected) = update(&program, args);
            assert_eq!(o.status.code(), Some(1), "{name} {args:?}");
            assert!(!connected, "{name} {args:?}");
            assert!(o.stdout.is_empty());
            let text = stderr(&o);
            assert!(
                text.starts_with("error: cannot update: pip installed `"),
                "{text}"
            );
            assert!(
                text.contains("hint: run `pip install --upgrade qclang`"),
                "{text}"
            );
            assert!(text.contains("--force-reinstall"), "{text}");
        }
        assert!(fs::read(&program).unwrap() == before);
    }
}

#[test]
fn a_program_from_an_archive_asks_github() {
    let (dir, program) = program_in("update_archive", "bin/qclang", None);
    // pip has installed a program too, but elsewhere.
    let metadata = dir.join("lib/python3.12/site-packages/qclang-0.4.0.dist-info");
    fs::create_dir_all(&metadata).unwrap();
    fs::write(metadata.join("RECORD"), "../../../other/qclang,,\n").unwrap();

    let (o, connected) = update(&program, &["--latest"]);
    assert!(connected, "{}", stderr(&o));
    assert_eq!(o.status.code(), Some(1));
    assert!(!stderr(&o).contains("pip"), "{}", stderr(&o));
}

#[test]
fn wrong_options_and_versions_do_not_reach_github() {
    let (_, program) = program_in("update_options", "qclang", None);
    for (args, status, message) in [
        (&["--yes"][..], 2, "--latest"),
        (&["--latest", "--tag", "v0.3.0"], 2, "cannot be used with"),
        (
            &["--tag", "newest"],
            1,
            "error: cannot update: `newest` is not a version such as v0.4.0",
        ),
        (&["--tag", "../../x", "--yes"], 1, "is not a version"),
        (
            &["--tag", concat!("v", env!("CARGO_PKG_VERSION"))],
            0,
            "is already installed",
        ),
        (
            &["--tag", env!("CARGO_PKG_VERSION")],
            0,
            "is already installed",
        ),
    ] {
        let (o, connected) = update(&program, args);
        assert_eq!(o.status.code(), Some(status), "{args:?}: {}", stderr(&o));
        assert!(stderr(&o).contains(message), "{args:?}: {}", stderr(&o));
        assert!(!connected, "{args:?}");
    }
}

/// `--quiet` hides the progress, and never an error.
#[test]
fn quiet_still_shows_why_an_update_failed() {
    let (_, program) = program_in("update_quiet", "qclang", None);
    let (o, _) = update(&program, &["--latest", "--quiet"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty());
    assert!(
        stderr(&o).starts_with("error: cannot update: "),
        "{}",
        stderr(&o)
    );
}
