//! The Stage 2 pass mark: a wrong gate in a textbook program stops the build.
//!
//! The programs are in `tests/stage2/`, and what they promise is written on their functions. To see
//! the score of each test: `cargo test --test stage2 -- --nocapture --test-threads=1`
use qclang_compiler::Compiler;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAMS: [&str; 3] = ["bell_pair", "teleportation", "deutsch_jozsa"];

/// One mistake in a program, and every promise that it breaks.
struct Bug {
    name: &'static str,
    old: &'static str,
    new: &'static str,
    broken: &'static [Broken],
}

struct Broken {
    /// The promise, as the program writes it. The error has to show this line.
    promise: &'static str,
    /// The input and the result for it, if `promise` is about every input.
    example: Option<(&'static str, &'static str)>,
    actual: &'static str,
}

const fn broken(promise: &'static str, actual: &'static str) -> Broken {
    Broken {
        promise,
        example: None,
        actual,
    }
}

const ANY: &str = "given any expect same as input";

const fn broken_for(given: &'static str, expected: &'static str, actual: &'static str) -> Broken {
    Broken {
        promise: ANY,
        example: Some((given, expected)),
        actual,
    }
}

// The results below are worked out by hand. Never paste compiler output here. The global phase of a
// state means nothing, so it is written with the same signs as the promise: `-|11>` for `|00> - |11>`.

const BELL_PAIR: &[Bug] = &[
    Bug {
        name: "missing H",
        old: "    H(a);\n",
        new: "",
        broken: &[
            broken("given 00 expect 00: 50%, 11: 50%", "00: 100%"),
            broken("given 00 expect |00> + |11>", "|00>"),
            broken("given 01 expect |01> + |10>", "|01>"),
            broken("given 10 expect |00> - |11>", "-|11>"),
            broken("given 11 expect |01> - |10>", "-|10>"),
        ],
    },
    Bug {
        name: "missing CNOT",
        old: "    CNOT(a, b);\n",
        new: "",
        broken: &[
            broken("given 00 expect 00: 50%, 11: 50%", "00: 50%, 10: 50%"),
            broken("given 00 expect |00> + |11>", "|00> + |10>"),
            broken("given 01 expect |01> + |10>", "|01> + |11>"),
            broken("given 10 expect |00> - |11>", "|00> - |10>"),
            broken("given 11 expect |01> - |10>", "|01> - |11>"),
        ],
    },
    Bug {
        name: "CNOT before H",
        old: "    H(a);\n    CNOT(a, b);\n",
        new: "    CNOT(a, b);\n    H(a);\n",
        broken: &[
            broken("given 00 expect 00: 50%, 11: 50%", "00: 50%, 10: 50%"),
            broken("given 00 expect |00> + |11>", "|00> + |10>"),
            broken("given 01 expect |01> + |10>", "|01> + |11>"),
            // The CNOT turns 10 into 11 first, and 11 into 10.
            broken("given 10 expect |00> - |11>", "|01> - |11>"),
            broken("given 11 expect |01> - |10>", "|00> - |10>"),
        ],
    },
    Bug {
        name: "phase only: extra Z",
        old: "    CNOT(a, b);\n",
        new: "    CNOT(a, b);\n    Z(a);\n",
        // `given 00 expect 00: 50%, 11: 50%` is still true, so it must not be reported.
        broken: &[
            broken("given 00 expect |00> + |11>", "|00> - |11>"),
            broken("given 01 expect |01> + |10>", "|01> - |10>"),
            broken("given 10 expect |00> - |11>", "|00> + |11>"),
            broken("given 11 expect |01> - |10>", "|01> + |10>"),
        ],
    },
];

const TELEPORTATION: &[Bug] = &[
    Bug {
        name: "phase only: missing Z",
        old: "        Z(bob);\n",
        new: "",
        broken: &[broken_for(
            "|0> + |1>",
            "|0> + |1>",
            "|0> + |1> (50%) or |0> - |1> (50%)",
        )],
    },
    Bug {
        name: "missing X",
        old: "        X(bob);\n",
        new: "",
        broken: &[broken_for("0", "|0>", "|0> (50%) or |1> (50%)")],
    },
    Bug {
        // 0 and 1 still arrive, but a superposition does not.
        name: "missing H for the pair",
        old: "    H(alice);\n",
        new: "",
        broken: &[broken_for(
            "|0> + |1>",
            "|0> + |1>",
            "|0> (50%) or |1> (50%)",
        )],
    },
    Bug {
        name: "phase only: extra S",
        old: "    return bob;\n",
        new: "    S(bob);\n    return bob;\n",
        broken: &[broken_for("|0> + |1>", "|0> + |1>", "|0> + i|1>")],
    },
    Bug {
        name: "swapped corrections X and Z",
        old: "        X(bob);\n    }\n    if (m1 == 1) {\n        Z(bob);\n",
        new: "        Z(bob);\n    }\n    if (m1 == 1) {\n        X(bob);\n",
        broken: &[broken_for("0", "|0>", "|0> (50%) or |1> (50%)")],
    },
    Bug {
        name: "swapped control and target",
        old: "    CNOT(msg, alice);\n",
        new: "    CNOT(alice, msg);\n",
        broken: &[broken_for("1", "|1>", "|0>")],
    },
];

const DEUTSCH_JOZSA: &[Bug] = &[
    Bug {
        name: "missing H for out",
        old: "    H(out);\n",
        new: "",
        broken: &[
            broken("given f = 2 expect 10: 100%", "00: 50%, 10: 50%"),
            broken("given f = 3 expect 11: 100%", "00: 50%, 11: 50%"),
        ],
    },
    Bug {
        name: "missing last H",
        old: "    H(asked.1);\n",
        new: "",
        broken: &[
            broken("given f = 0 expect 00: 100%", "00: 50%, 01: 50%"),
            broken("given f = 1 expect 00: 100%", "00: 50%, 01: 50%"),
            broken("given f = 2 expect 10: 100%", "10: 50%, 11: 50%"),
            broken("given f = 3 expect 11: 100%", "10: 50%, 11: 50%"),
        ],
    },
    Bug {
        name: "missing CNOT in x xor y",
        old: "        CNOT(y, out);\n",
        new: "",
        broken: &[
            broken("given 110, f = 3 expect exactly |110>", "|111>"),
            broken("given f = 3 expect 11: 100%", "10: 100%"),
        ],
    },
    Bug {
        // The answer is still 00, so only the promise of the oracle sees it.
        name: "missing X in the constant 1",
        old: "        X(out);\n",
        new: "",
        broken: &[broken("given 110, f = 1 expect exactly |111>", "|110>")],
    },
    Bug {
        name: "swapped control and target",
        old: "    if (f == 2) {\n        CNOT(x, out);\n",
        new: "    if (f == 2) {\n        CNOT(out, x);\n",
        broken: &[
            broken("given 110, f = 2 expect exactly |111>", "|110>"),
            broken("given f = 2 expect 10: 100%", "00: 100%"),
        ],
    },
    Bug {
        name: "phase only: extra Z",
        old: "    H(asked.0);\n",
        new: "    Z(asked.0);\n    H(asked.0);\n",
        broken: &[
            broken("given f = 0 expect 00: 100%", "10: 100%"),
            broken("given f = 1 expect 00: 100%", "10: 100%"),
            broken("given f = 2 expect 10: 100%", "00: 100%"),
            broken("given f = 3 expect 11: 100%", "01: 100%"),
        ],
    },
];

fn source(program: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/stage2")
        .join(program)
        .with_extension("qc");
    fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

/// Write a program into an empty folder of its own.
fn folder_with(test: &str, program: &str, source: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("stage2")
        .join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(program).with_extension("qc"), source).unwrap();
    dir
}

/// Run `qclang check` or `qclang compile`: the exit status and the messages.
fn qclang(command: &str, dir: &Path, program: &str) -> (Option<i32>, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_qclang"))
        .args([command, &format!("{}.qc", program), "--color=never"])
        .current_dir(dir)
        .output()
        .expect("failed to run qclang");
    assert!(done.stdout.is_empty(), "messages belong on stderr");
    (done.status.code(), String::from_utf8(done.stderr).unwrap())
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The report of a broken promise, up to the hint.
fn report_of(broken: &Broken, program: &str, source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let at = lines.iter().position(|l| l.trim() == broken.promise);
    let at = at.unwrap_or_else(|| panic!("{} does not promise: {}", program, broken.promise));
    let function = lines[..at]
        .iter()
        .rev()
        .find_map(|l| l.strip_prefix("fn "))
        .and_then(|l| l.split('(').next())
        .unwrap();
    let (given, expected) = broken.example.unwrap_or_else(|| {
        let promise = broken.promise.strip_prefix("given ").unwrap();
        let (given, expected) = promise.split_once(" expect ").unwrap();
        (given, expected.trim_start_matches("exactly "))
    });
    let number = (at + 1).to_string();
    let pad = " ".repeat(number.len());
    format!(
        "error[promise]: '{function}' does not do what it promises
{pad}--> {program}.qc:{number}:5
{pad} |
{number} |     {line}
{pad} |     {carets}
{pad} |
{pad} = given:    {given}
{pad} = expected: {expected}
{pad} = actual:   {actual}
",
        line = broken.promise,
        carets = "^".repeat(broken.promise.len()),
        actual = broken.actual,
    )
}

/// Why this bug does not count as caught, if it does not.
fn problem_with(bug: &Bug, program: &str, dir: &Path, source: &str) -> Option<String> {
    for command in ["check", "compile"] {
        let (status, messages) = qclang(command, dir, program);
        if status != Some(1) {
            return Some(format!("`{command}` exits with {status:?}, not with 1"));
        }
        for broken in bug.broken {
            let report = report_of(broken, program, source);
            if !messages.contains(&report) {
                return Some(format!(
                    "`{command}` should say:\n{report}\nbut says:\n{messages}"
                ));
            }
        }
        let count = messages.matches("error[").count();
        if count != bug.broken.len() {
            return Some(format!(
                "`{command}` gives {count} errors, not {}:\n{messages}",
                bug.broken.len()
            ));
        }
        let files = files_in(dir);
        if files != [format!("{program}.qc")] {
            return Some(format!("`{command}` leaves files behind: {files:?}"));
        }
    }
    None
}

/// Print the score, add it to the page named by `STAGE2_SUMMARY`, and fail if there is a problem.
#[track_caller]
fn score(title: &str, total: usize, problems: &[String]) {
    let score = format!("{}: {}/{}", title, total - problems.len(), total);
    println!("{score}");
    if let Some(page) = std::env::var_os("STAGE2_SUMMARY") {
        let mut page = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(page)
            .unwrap();
        writeln!(page, "- {score}").unwrap();
    }
    assert!(problems.is_empty(), "{score}\n\n{}", problems.join("\n\n"));
}

#[test]
fn correct_programs_build() {
    let mut problems = Vec::new();
    for program in PROGRAMS {
        let source = source(program);
        let promises = source.matches("    given ").count();
        let kept = match promises {
            1 => "1 promise kept".to_string(),
            n => format!("{n} promises kept"),
        };
        let dir = folder_with(&format!("{program}_correct"), program, &source);
        for command in ["check", "compile"] {
            let (status, messages) = qclang(command, &dir, program);
            // Two lines: the file and the summary. A warning would be a third.
            if status != Some(0) || !messages.contains(&kept) || messages.lines().count() != 2 {
                problems.push(format!("{program}: `{command}` says:\n{messages}"));
                break;
            }
        }
        if files_in(&dir) != [format!("{program}.qasm"), format!("{program}.qc")] {
            problems.push(format!("{program}: no .qasm file"));
        }
    }
    score("Textbook programs building", PROGRAMS.len(), &problems);
}

#[test]
fn a_wrong_gate_stops_the_build() {
    println!();
    let mut problems = Vec::new();
    let mut total = 0;
    for (program, bugs) in PROGRAMS
        .into_iter()
        .zip([BELL_PAIR, TELEPORTATION, DEUTSCH_JOZSA])
    {
        let correct = source(program);
        for (n, bug) in bugs.iter().enumerate() {
            assert_eq!(correct.matches(bug.old).count(), 1, "{}", bug.old);
            let source = correct.replace(bug.old, bug.new);
            let dir = folder_with(&format!("{program}_{n}"), program, &source);
            let problem = problem_with(bug, program, &dir, &source);
            let verdict = if problem.is_some() {
                "MISSED "
            } else {
                "stopped"
            };
            println!("  {verdict}  {program}: {}", bug.name);
            problems.extend(problem.map(|p| format!("{program}, {}: {p}", bug.name)));
            total += 1;
        }
    }
    score("Broken programs stopped", total, &problems);
}

/// Every way to remove one gate, use another gate in its place, or turn it round. An additional gate
/// is not tried everywhere, because some change nothing, such as `Z` on a new `|0>`.
#[test]
fn any_single_wrong_gate_is_noticed() {
    let mut problems = Vec::new();
    let mut total = 0;
    for program in PROGRAMS {
        let source = source(program);
        let lines: Vec<&str> = source.lines().collect();
        let main = lines.iter().position(|l| l.starts_with("fn main")).unwrap();
        let mut gates = 0;
        for (n, line) in lines[..main].iter().enumerate() {
            let Some((gate, qubits)) = gate_call(line) else {
                continue;
            };
            gates += 1;
            let mut others = vec![String::new()];
            if let [a, b] = qubits[..] {
                others.extend([format!("{gate}({b}, {a});"), format!("SWAP({a}, {b});")]);
            } else {
                let single = ["H", "X", "Y", "Z", "S", "T"]
                    .iter()
                    .filter(|g| **g != gate);
                others.extend(single.map(|g| format!("{g}({});", qubits[0])));
            }
            for other in others {
                let mut wrong = lines.clone();
                wrong[n] = &other;
                total += 1;
                let errors = Compiler::build(&wrong.join("\n"), false).err();
                let caught = errors.is_some_and(|errors| {
                    errors
                        .iter()
                        .all(|e| e.to_string().starts_with("Promise error"))
                });
                if !caught {
                    problems.push(format!("{program}:{}: {line} -> {other:?}", n + 1));
                }
            }
        }
        assert!(gates >= 2, "found only {gates} gates in {program}");
    }
    score("Single wrong gates noticed", total, &problems);
}

/// `CNOT(a, b);` is the gate `CNOT` on `a` and `b`.
fn gate_call(line: &str) -> Option<(&str, Vec<&str>)> {
    let (gate, qubits) = line.trim().strip_suffix(");")?.split_once('(')?;
    let is_gate = gate.bytes().all(|b| b.is_ascii_uppercase());
    is_gate.then(|| (gate, qubits.split(", ").collect()))
}
