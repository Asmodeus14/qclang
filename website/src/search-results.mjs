// What a search engine shows for a page of the documentation: the title and the description. The page
// itself keeps its own heading. Search engines cut titles after about 60 and descriptions after about
// 155 characters; `npm test` checks the lengths. A page that is not here gets "QCLang — " with its
// heading, and its first sentences.
export default {
  index: [
    "QCLang Documentation — Quantum Language for OpenQASM 3",
    "Guides and reference for QCLang, a quantum programming language with a compiler in Rust: affine types, promises checked by simulation, OpenQASM 3 output.",
  ],
  "getting-started/quickstart": [
    "QCLang Quickstart — Write and Compile a Quantum Program",
    "Install QCLang with pip, write a small quantum program, compile it to OpenQASM 3, and see how the compiler explains a mistake. On Windows and Linux.",
  ],
  "getting-started/installation": [
    "QCLang Installation — pip, Download or Rust Source",
    "Install QCLang with pip on Windows or Linux, download the program from GitHub, or build it from source with Rust. Also how to update and uninstall it.",
  ],
  "getting-started/first-quantum-program": [
    "QCLang Tutorial — Your First Quantum Program, a Bell Pair",
    "Build a Bell pair in QCLang step by step: what the compiler does with each line, the OpenQASM 3 output, and the errors for a qubit that is used twice.",
  ],
  "language/syntax": [
    "QCLang Syntax — Language Reference",
    "Reference for the syntax of QCLang: literals, declarations, qubits and registers, functions, quantum gates, measurements, loops, conditions and promises.",
  ],
  "language/promises": [
    "QCLang Promises — Check Quantum Functions at Compile Time",
    "With given and expect, a QCLang function states what it does. The compiler checks it by exact simulation on every build, including phases, up to 20 qubits.",
  ],
  "language/affine-ownership": [
    "QCLang Affine Types — Qubits That Cannot Be Copied",
    "How affine types protect qubits in QCLang: copying a qubit, using it after its measurement, or passing it twice to one gate is an error at compile time.",
  ],
  "language/type-system": [
    "QCLang Type System — Quantum and Classical Types",
    "The types of QCLang, from qubits, registers and measured bits to int, float, tuples and structs: conversions, operators, and what the compiler checks.",
  ],
  "language/classical-control-flow": [
    "QCLang Control Flow — Loops, Conditions and Measurements",
    "QCLang runs classical code at compile time and unrolls loops. An if on a measurement result becomes a real if in the OpenQASM 3 output of the compiler.",
  ],
  "language/quantum-operations": [
    "QCLang Quantum Gates, Qubits and Measurements",
    "Every quantum gate of QCLang, from H and CNOT to CCX and the general gate U, with its angles and its OpenQASM 3 name, and how to create and measure qubits.",
  ],
  "language/modules": [
    "QCLang Modules — Programs with Several Files",
    "Split a QCLang program into several files with import and pub fn, use the standard library std, and describe a project and its folders with qclang.toml.",
  ],
  "language/standard-library": [
    "QCLang Standard Library — GHZ States and the CCZ Gate",
    "The standard library std is part of the QCLang compiler. It starts with a CCZ gate in std::gates and a GHZ state in std::states, both checked by promises.",
  ],
  "compiler/code-generation": [
    "QCLang Code Generation — OpenQASM 3 Output",
    "How the QCLang compiler writes OpenQASM 3: a register for each variable, the mapping of the gates to stdgates.inc, and the validation with Qiskit's parser.",
  ],
  "cli/commands": [
    "QCLang CLI — Commands and Options",
    "All commands of the qclang compiler with their options and exit codes: compile to OpenQASM 3, check promises, run circuits on simulators, test and update.",
  ],
  "cli/configuration": [
    "QCLang CLI Configuration — Variables and Exit Codes",
    "Environment variables, colours, output streams and exit codes of the qclang command, and which Python it uses to run circuits with Qiskit's simulators.",
  ],
  "runtime/execution-model": [
    "QCLang Execution Model — Registers and Bit Order",
    "What a compiled QCLang program means: one quantum circuit in OpenQASM 3, with its registers and its bit order, and what changes on real quantum hardware.",
  ],
  "runtime/runtime-architecture": [
    "QCLang Execution Providers — Simulators and Qiskit",
    "How qclang run executes a compiled circuit: the built-in simulator, Qiskit's ideal simulator, noisy device models, and the untested IBM Quantum provider.",
  ],
  "runtime/qiskit": [
    "QCLang for Qiskit Users — Load OpenQASM 3 in Python",
    "Use QCLang with Qiskit 2: check a quantum program at compile time, load its OpenQASM 3 output in Python, or run it on Qiskit's simulators from the shell.",
  ],
  "runtime/ibm-quantum": [
    "QCLang on IBM Quantum — Setup, Untested on Hardware",
    "Setup and options of the QCLang provider for IBM Quantum, which is untested on real hardware, and how to try a circuit with a noisy device model first.",
  ],
  "related-work": [
    "QCLang Compared with Guppy, Q#, Silq, Qrisp and MQT QCEC",
    "How QCLang compares with the quantum languages Guppy, Q#, Silq and Qrisp and with the checker MQT QCEC, and when one of them is the better choice.",
  ],
  "development/implementation-status": [
    "QCLang Implementation Status — What Works Today",
    "Which features of the QCLang language and compiler are implemented, experimental, planned or missing in the current version, and which tests cover them.",
  ],
  "development/contributing": [
    "QCLang Contributor Guide — Work on the Rust Compiler",
    "How to work on QCLang: where the parts of the Rust compiler are, which tests a change needs, how to update the images, and how to open a pull request.",
  ],
  "development/testing": [
    "QCLang Testing — How the Compiler Is Tested",
    "How the QCLang compiler is tested: Rust tests, golden OpenQASM 3 files, an independent simulator, comparisons with Qiskit, and tests of the playground.",
  ],
  "development/roadmap": [
    "QCLang Roadmap — Stages and Plans",
    "The roadmap of QCLang: the stages of the project, what each of them delivered, and the plans for the quantum language, its compiler and its libraries.",
  ],
  "development/next-steps": [
    "QCLang Next Steps — Tasks for the Compiler",
    "Eight tasks for the QCLang compiler in the order of their dependencies, from source locations to smarter gate cancellation, and which of them are done.",
  ],
  "development/rfc-stdlib-and-modules": [
    "QCLang RFC — Modules and a Standard Library",
    "The design of modules and a standard library for QCLang: core gates, named registers, imports and inout parameters, and which of these steps work today.",
  ],
  "development/rfc-standalone-v1-architecture": [
    "QCLang RFC — Version 1.0 as a Standalone Language",
    "The proposal for QCLang 1.0 as a standalone quantum language: what the compiler should guarantee, the milestones on the way, the risks and open questions.",
  ],
  "compiler/architecture": [
    "QCLang Compiler Architecture — Overview of the Rust Code",
    "How the QCLang compiler is built in Rust: from the lexer and a type checker with affine ownership to the verified circuit and the OpenQASM 3 output.",
  ],
  "compiler/compilation-pipeline": [
    "QCLang Compilation Pipeline — From Source to OpenQASM 3",
    "The nine phases of the QCLang compiler, from lexing and ownership checks to promises checked by exact simulation and OpenQASM 3, with a worked example.",
  ],
  "compiler/intermediate-representation": [
    "QCLang Intermediate Representation — Inside the Compiler",
    "How the QCLang compiler represents a circuit internally: structure, operations, source locations and verification. This is not the QIR of the QIR Alliance.",
  ],
  "compiler/optimization": [
    "QCLang Optimization — Gate Cancellation and Dead Qubits",
    "With -O, the QCLang compiler cancels neighbouring gates and removes qubits that no measurement needs. What each pass guarantees, and how it is tested.",
  ],
  "research/quantum-semantics": [
    "QCLang Quantum Semantics — What a Program Means",
    "What a QCLang program means, informally: the quantum state, gates and measurements, observable behaviour, and why the types are affine and not linear.",
  ],
  "research/design-decisions": [
    "QCLang Design Decisions — Reasons and Alternatives",
    "Design decisions of QCLang with their reasons and alternatives, such as classical code at compile time, two affine checks, and OpenQASM 3 as only output.",
  ],
  "development/initial-audit": [
    "QCLang Audit of November 2026 — Historical Document",
    "Historical audit of the QCLang compiler from 12 November 2026, before its stabilization: what worked, the known bugs and the missing tests. Not updated.",
  ],
  "development/final-report": [
    "QCLang Report of November 2026 — Historical Document",
    "Historical report of 12 November 2026 on the stabilization of the QCLang compiler: which bugs were fixed, the new tests, and what was left. Not updated.",
  ],
};
