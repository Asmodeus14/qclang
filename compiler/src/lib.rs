//! QCLang compiler library.
//!
//! Pipeline (see `docs/compiler/compilation-pipeline.md`):
//!
//! ```text
//! source -> lexer -> parser -> semantic analysis -> ownership (affine) check
//!        -> QIR builder (constant evaluation + unrolling) -> QIR verifier
//!        -> promise check (`given ... expect ...`)
//!        -> [optimizer, if enabled -> QIR verifier] -> OpenQASM 3 emitter
//! ```
//!
//! "QIR" in this crate is QCLang's own internal IR; it is not the QIR
//! Alliance / LLVM-based Quantum Intermediate Representation.
pub mod ast;
pub mod codegen;
pub mod diagnostic;
pub mod error;
#[cfg(feature = "cli")]
pub mod execution;
pub mod highlight;
pub mod lexer;
pub mod parser;
pub mod program;
pub mod promise;
pub mod qir;
pub mod semantics;
#[cfg(feature = "cli")]
pub mod simulator;
pub mod statevector;
#[cfg(feature = "cli")]
pub mod update;

use ast::{Program, Span};
use codegen::QASMGenerator;
use diagnostic::{Diagnostic, Phase};
use parser::Parser;
use promise::{PromiseCounts, PromiseReport};
use qir::analysis::QirAnalyzer;
use qir::builder::QirBuilder;
use qir::optimizer::QirOptimizer;
use qir::QirModule;
use semantics::{OwnershipChecker, SemanticAnalyzer, TypeRegistry};

/// Compiler version (the crate version from `Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(feature = "cli")]
pub fn build_timestamp() -> String {
    let now = std::time::SystemTime::now();
    let dt = chrono::DateTime::<chrono::Utc>::from(now);
    dt.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Short git commit hash captured by `build.rs` ("unknown" outside a checkout).
pub fn git_commit_hash() -> String {
    env!("GIT_HASH").to_string()
}

/// Statistics about the generated OpenQASM program.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CompileStats {
    /// Qubits in all registers of the output.
    pub qubits: usize,
    /// Classical bits in all registers of the output.
    pub cbits: usize,
    /// Gate instructions emitted (excluding measurements).
    pub gates: usize,
    pub measurements: usize,
    /// Longest chain of instructions sharing a qubit or classical bit.
    pub depth: usize,
}

impl CompileStats {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn total_operations(&self) -> usize {
        self.gates + self.measurements
    }
}

/// The result of a successful compilation.
#[derive(Debug, Clone)]
pub struct CompilationResult {
    pub qasm: String,
    pub stats: CompileStats,
    /// The verified (and, if requested, optimized) IR.
    pub ir: QirModule,
    /// Non-fatal diagnostics.
    pub warnings: Vec<Diagnostic>,
    /// How many `expect` promises were checked.
    pub promises: PromiseCounts,
}

/// A program that passed every check except its promises.
struct Checked {
    program: Program,
    types: TypeRegistry,
    ir: QirModule,
    warnings: Vec<Diagnostic>,
}

pub struct Compiler;

impl Compiler {
    pub fn new() -> Self {
        Self
    }

    pub fn version() -> &'static str {
        VERSION
    }

    /// Human-readable list of what this build actually implements.
    pub fn capabilities() -> Vec<&'static str> {
        vec![
            "Frontend",
            "- Lexer, recursive-descent parser, type checking (int, float, bool, string, qubit, qreg, cbit, arrays, tuples, structs, type aliases)",
            "- Affine ownership checking: no cloning, no use after measurement, distinct gate operands",
            "Lowering (QCLang internal IR)",
            "- Compile-time evaluation of classical code; for/qfor/while unrolling; constant if",
            "- User function calls, pasted in at each call (no recursion); `inout` parameters",
            "- if/else on a measurement result (one bit at a time)",
            "- IR verifier (qubit linearity on the unrolled circuit)",
            "Promises (checked by simulation on every build)",
            "- given/expect: percentages, exact states, `same as` another function, `given any` for every input",
            "Optimizations (-O)",
            "- Adjacent inverse-gate cancellation (state-preserving)",
            "- Dead-qubit elimination (preserves measured-bit distribution)",
            "Backend",
            "- OpenQASM 3 (stdgates.inc): gates, measure, if/else",
            "- Gates: h x y z s sdg t tdg sx p rx ry rz cx cy cz ch cp crx cry crz swap ccx cswap",
            "Execution (`qclang run --provider ...`)",
            "- local: built-in statevector simulator (no dependencies)",
            "- qiskit-sim: ideal Qiskit simulation; ibm-fake: noisy local models of IBM devices",
            "- ibm: IBM Quantum hardware via Qiskit Runtime, never tried on the live service (needs Python, qiskit-ibm-runtime and an IBM Quantum account)",
            "Not supported yet",
            "- qif, loops controlled by a measurement, QIR-Alliance QIR, non-IBM hardware",
        ]
    }

    /// Lex and parse QCLang source.
    ///
    /// On failure, returns every diagnostic of the first failing phase.
    pub fn parse_source(source: &str) -> Result<Program, Vec<Diagnostic>> {
        let at = |line, column| Span::new(line, column, 0, 0);
        let (tokens, lex_errors) = lexer::lex(source);
        if !lex_errors.is_empty() {
            return Err(lex_errors
                .iter()
                .map(|e| Diagnostic::error(Phase::Lexer, &at(e.line, e.column), &e.message, e.hint))
                .collect());
        }

        let mut parser = Parser::new(tokens.into_iter(), source.to_string());
        let program = parser.parse_program();
        if !parser.errors.is_empty() {
            return Err(parser
                .errors
                .iter()
                .map(|e| {
                    Diagnostic::error(Phase::Parser, &at(e.line, e.column), &e.message, &e.hint)
                })
                .collect());
        }
        Ok(program)
    }

    /// Like [`Compiler::parse_source`], with plain-text errors.
    pub fn parse(source: &str) -> Result<Program, Vec<String>> {
        Self::parse_source(source).map_err(texts)
    }

    /// Like [`Compiler::build`], with plain-text errors.
    pub fn compile_with_stats(
        source: &str,
        optimize: bool,
    ) -> Result<CompilationResult, Vec<String>> {
        Self::build(source, optimize).map_err(texts)
    }

    /// Compile QCLang source to OpenQASM 3.
    ///
    /// On failure, returns every diagnostic of the first failing phase.
    pub fn build(source: &str, optimize: bool) -> Result<CompilationResult, Vec<Diagnostic>> {
        Self::build_with_reports(source, optimize).0
    }

    /// Like [`Compiler::build`], and also returns how each promise turned out. The list is empty if
    /// an error stops the build before the promises are checked.
    pub fn build_with_reports(
        source: &str,
        optimize: bool,
    ) -> (
        Result<CompilationResult, Vec<Diagnostic>>,
        Vec<PromiseReport>,
    ) {
        let mut reports = Vec::new();
        let result = Self::check_circuit(source)
            .and_then(|checked| Self::finish(checked, optimize, &mut reports));
        (result, reports)
    }

    /// The verified circuit of `main`, without a look at the promises. For simulation: a program
    /// with a broken promise still does something.
    pub fn circuit(source: &str) -> Result<QirModule, Vec<Diagnostic>> {
        Self::check_circuit(source).map(|checked| checked.ir)
    }

    fn check_circuit(source: &str) -> Result<Checked, Vec<Diagnostic>> {
        // 1-2. LEXING AND PARSING
        let program = Self::parse_source(source)?;

        // 3. SEMANTIC ANALYSIS (types, scopes)
        let mut semantic_analyzer = SemanticAnalyzer::new();
        semantic_analyzer.analyze_program(&program)?;
        let mut warnings = semantic_analyzer.get_warnings().to_vec();

        // 4. AFFINE OWNERSHIP CHECK
        let mut ownership = OwnershipChecker::new();
        ownership.set_type_registry(semantic_analyzer.get_type_registry().clone());
        ownership.check_program(&program)?;

        // 5. QIR GENERATION
        let mut qir_builder = QirBuilder::new();
        let ir = qir_builder.build_from_program(&program)?;
        warnings.extend(qir_builder.warnings().iter().cloned());

        // 6. QIR VERIFICATION
        let mut verifier = QirAnalyzer::new();
        if !verifier.analyze_module(&ir) {
            return Err(verifier.get_errors().to_vec());
        }

        Ok(Checked {
            program,
            types: semantic_analyzer.get_type_registry().clone(),
            ir,
            warnings,
        })
    }

    fn finish(
        checked: Checked,
        optimize: bool,
        reports: &mut Vec<PromiseReport>,
    ) -> Result<CompilationResult, Vec<Diagnostic>> {
        let Checked {
            program,
            types,
            ir: mut qir_module,
            mut warnings,
        } = checked;

        // 7. PROMISES (before the optimizer, which removes gates on qubits that
        //    are never measured)
        promise::check_program(&program, &types, &mut warnings, reports)?;

        // 8. OPTIMIZATION (re-verified afterwards)
        if optimize {
            QirOptimizer::new(true).optimize_module(&mut qir_module);
            let mut verifier = QirAnalyzer::new();
            if !verifier.analyze_module(&qir_module) {
                // The circuit was correct before, so this is never the program's fault.
                let errors = verifier.get_errors().iter();
                return Err(errors
                    .map(|e| Diagnostic {
                        span: e.span.clone(),
                        ..Diagnostic::internal(
                            "IR verification error after optimization",
                            e.message.clone(),
                        )
                    })
                    .collect());
            }
        }

        // 9. CODE GENERATION (OpenQASM 3)
        let mut qasm_generator = QASMGenerator::new();
        let qasm = qasm_generator.generate(&qir_module).map_err(|errors| {
            let internal = |e| Diagnostic::internal("Code generation error", e);
            errors.into_iter().map(internal).collect::<Vec<_>>()
        })?;

        let stats = CompileStats {
            qubits: qasm_generator.qubit_count(),
            cbits: qasm_generator.cbit_count(),
            gates: qasm_generator.gate_count(),
            measurements: qasm_generator.measurement_count(),
            depth: qasm_generator.depth(),
        };

        Ok(CompilationResult {
            qasm,
            stats,
            ir: qir_module,
            warnings,
            promises: PromiseCounts::of(reports),
        })
    }

    /// Compile with optimizations enabled and return only the OpenQASM text.
    pub fn compile(source: &str) -> Result<String, Vec<String>> {
        Self::compile_with_stats(source, true).map(|res| res.qasm)
    }

    pub fn compile_with_diagnostics(source: &str) -> (Result<String, Vec<String>>, CompileStats) {
        match Self::compile_with_stats(source, true) {
            Ok(res) => (Ok(res.qasm), res.stats),
            Err(e) => (Err(e), CompileStats::default()),
        }
    }
}

fn texts(errors: Vec<Diagnostic>) -> Vec<String> {
    errors.iter().map(Diagnostic::to_string).collect()
}

impl Default for Compiler {
    fn default() -> Self {
        Self::new()
    }
}
