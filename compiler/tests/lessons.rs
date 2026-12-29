//! The lessons of the playground: every start breaks its promises as intended, and every solution
//! keeps them.
//!
//! The programs are in `playground/src/lessons/`. The browser tests check the same on the page.
mod common;
use common::body;
use qclang_compiler::diagnostic::Phase;
use qclang_compiler::promise::PromiseStatus;
use qclang_compiler::Compiler;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

struct Lesson {
    folder: &'static str,
    /// How many promises there are, and which ones the start breaks.
    promises: usize,
    broken: &'static [Broken],
    /// What a student can try on the way to the solution.
    steps: &'static [Step],
}

/// The function, its promise, and what the function does instead.
type Broken = (&'static str, &'static str, &'static str);

struct Step {
    name: &'static str,
    /// Each text of the start, and what takes its place.
    edits: &'static [(&'static str, &'static str)],
    broken: &'static [Broken],
}

// The results are worked out by hand. Never paste compiler output here.
const LESSONS: [Lesson; 5] = [
    Lesson {
        folder: "one-qubit",
        promises: 4,
        broken: &[
            ("one", "given 0 expect |1>", "|0>"),
            ("plus", "given 0 expect |0> + |1>", "|0>"),
            ("minus", "given 0 expect |0> - |1>", "|0> + |1>"),
        ],
        steps: &[],
    },
    Lesson {
        folder: "entanglement",
        promises: 4,
        broken: &[
            (
                "equal",
                "given 00 expect 00: 50%, 11: 50%",
                "00: 50%, 10: 50%",
            ),
            ("equal", "given 00 expect |00> + |11>", "|00> + |10>"),
            ("opposite", "given 00 expect 01: 50%, 10: 50%", "00: 100%"),
            ("opposite", "given 00 expect |01> + |10>", "|00>"),
        ],
        steps: &[],
    },
    Lesson {
        folder: "teleportation",
        promises: 3,
        broken: &[
            ("teleport", "given 0 expect |0>", "|1>"),
            ("teleport", "given 1 expect |1>", "|0>"),
            (
                "teleport",
                "given any expect same as input",
                "|0> (50%) or |1> (50%)",
            ),
        ],
        steps: &[Step {
            name: "only the first correction: 0 and 1 arrive, but a superposition does not",
            edits: &[("// if (m2", "if (m2")],
            broken: &[(
                "teleport",
                "given any expect same as input",
                "|0> + |1> (50%) or |0> - |1> (50%)",
            )],
        }],
    },
    Lesson {
        folder: "deutsch-jozsa",
        promises: 4,
        broken: &[
            (
                "deutsch_jozsa",
                "given f = 0 expect 00: 100%",
                "00: 25%, 01: 25%, 10: 25%, 11: 25%",
            ),
            (
                "deutsch_jozsa",
                "given f = 1 expect 00: 100%",
                "00: 25%, 01: 25%, 10: 25%, 11: 25%",
            ),
            (
                "deutsch_jozsa",
                "given f = 2 expect 10: 100%",
                "00: 25%, 01: 25%, 10: 25%, 11: 25%",
            ),
            (
                "deutsch_jozsa",
                "given f = 3 expect 11: 100%",
                "00: 25%, 01: 25%, 10: 25%, 11: 25%",
            ),
        ],
        steps: &[Step {
            name: "only the last H gates: the answer is in `out`, not in the signs",
            edits: &[(
                "into a result.\n",
                "into a result.\n    H(asked.0);\n    H(asked.1);\n",
            )],
            broken: &[
                (
                    "deutsch_jozsa",
                    "given f = 2 expect 10: 100%",
                    "00: 50%, 10: 50%",
                ),
                (
                    "deutsch_jozsa",
                    "given f = 3 expect 11: 100%",
                    "00: 50%, 11: 50%",
                ),
            ],
        }],
    },
    Lesson {
        folder: "grover",
        promises: 5,
        broken: &[
            (
                "search",
                "expect 11: 100%",
                "00: 25%, 01: 25%, 10: 25%, 11: 25%",
            ),
            ("mark", "given 10 expect exactly |10>", "|11>"),
            ("mark", "given 11 expect exactly -|11>", "|10>"),
            (
                "mirror",
                "given 00 expect |00> - |01> - |10> - |11>",
                "|00>",
            ),
        ],
        steps: &[
            Step {
                name: "only `mark`: without the X gates, `mirror` finds the wrong item",
                edits: &[("CNOT(a, b);", "H(b);\n    CNOT(a, b);\n    H(b);")],
                broken: &[
                    ("search", "expect 11: 100%", "00: 100%"),
                    (
                        "mirror",
                        "given 00 expect |00> - |01> - |10> - |11>",
                        "|00> + |01> + |10> - |11>",
                    ),
                ],
            },
            Step {
                name: "Z instead of CNOT: also changes the sign of |01>",
                edits: &[("CNOT(a, b);", "Z(b);")],
                broken: &[
                    // |++> becomes |+->, then |01>, and the last H gates spread that out again
                    (
                        "search",
                        "expect 11: 100%",
                        "00: 25%, 01: 25%, 10: 25%, 11: 25%",
                    ),
                    ("mark", "given 01 expect exactly |01>", "-|01>"),
                    (
                        "mirror",
                        "given 00 expect |00> - |01> - |10> - |11>",
                        // The phase means nothing here, so it has the sign of the promise
                        "-|01>",
                    ),
                ],
            },
        ],
    },
];

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../playground/src/lessons")
}

fn read(lesson: &Lesson, name: &str) -> String {
    let path = folder().join(lesson.folder).join(name);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e))
        .replace("\r\n", "\n")
}

/// The promises of a program in order, as it writes them.
fn promises(source: &str) -> Vec<&str> {
    let lines = source.lines().map(str::trim);
    lines
        .filter(|line| line.starts_with("given ") || line.starts_with("expect "))
        .collect()
}

/// `source` has to break exactly the promises in `expected`, and have no other mistake.
fn breaks(what: &str, lesson: &Lesson, source: &str, expected: &[Broken]) {
    let (result, reports) = Compiler::build_with_reports(source, false);
    assert_eq!(reports.len(), lesson.promises, "{what}: promises");
    let errors = match result {
        Ok(_) => panic!("{what}: nothing is broken"),
        Err(errors) => errors,
    };
    let mut found = Vec::new();
    for error in &errors {
        assert_eq!(error.phase, Phase::Promise, "{what}: {}", error.message);
        let line = error.span.as_ref().unwrap().line;
        let actual = error.notes.iter().find(|(name, _)| *name == "actual");
        found.push((
            error.message.split('\'').nth(1).unwrap(),
            source.lines().nth(line - 1).unwrap().trim(),
            actual.map(|(_, text)| text.as_str()).unwrap(),
        ));
    }
    assert_eq!(found, expected, "{what}");
    let kept = reports.iter().filter(|r| r.status == PromiseStatus::Kept);
    assert_eq!(kept.count(), lesson.promises - expected.len(), "{what}");
    // The page also shows what the program does.
    assert!(Compiler::circuit(source).is_ok(), "{what}: circuit");
}

#[test]
fn every_start_breaks_its_promises_as_intended() {
    for lesson in &LESSONS {
        let start = read(lesson, "start.qc");
        breaks(lesson.folder, lesson, &start, lesson.broken);
    }
}

#[test]
fn a_step_in_the_right_direction_shows() {
    for lesson in &LESSONS {
        for step in lesson.steps {
            let mut source = read(lesson, "start.qc");
            for (old, new) in step.edits {
                assert_eq!(source.matches(old).count(), 1, "{}: {old}", step.name);
                source = source.replace(old, new);
            }
            breaks(step.name, lesson, &source, step.broken);
        }
    }
}

#[test]
fn every_solution_keeps_the_same_promises() {
    for lesson in &LESSONS {
        let name = lesson.folder;
        let solution = read(lesson, "solution.qc");
        let (result, reports) = Compiler::build_with_reports(&solution, false);
        let done = result.unwrap_or_else(|errors| panic!("{name}: {}", errors[0].message));
        assert!(done.warnings.is_empty(), "{name}: warnings");
        assert_eq!(reports.len(), lesson.promises, "{name}: promises");
        assert!(
            reports.iter().all(|r| r.status == PromiseStatus::Kept),
            "{name}: not every promise is kept"
        );
        let start = read(lesson, "start.qc");
        assert_eq!(promises(&start), promises(&solution), "{name}");
        assert_eq!(promises(&start).len(), lesson.promises, "{name}");
    }
}

#[test]
fn the_lessons_need_only_four_gates() {
    for lesson in &LESSONS {
        let qasm = Compiler::compile(&read(lesson, "solution.qc")).unwrap();
        let instructions = body(&qasm);
        let gates = instructions.iter().filter(|line| line.contains(" q["));
        let used: BTreeSet<&str> = gates
            .filter(|line| !line.contains("measure"))
            .map(|gate| gate.split(' ').next().unwrap())
            .collect();
        let known = BTreeSet::from(["cx", "h", "x", "z"]);
        assert!(!used.is_empty(), "{}", lesson.folder);
        assert!(used.is_subset(&known), "{}: {used:?}", lesson.folder);
    }
}

#[test]
fn every_lesson_is_tested() {
    let mut found: Vec<String> = fs::read_dir(folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    let mut tested: Vec<&str> = LESSONS.iter().map(|lesson| lesson.folder).collect();
    tested.sort();
    assert_eq!(found, tested);
}
