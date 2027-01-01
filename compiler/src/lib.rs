//! QCLang compiler library.
//!
//! Pipeline (see `docs/compiler/compilation-pipeline.md`):
//!
//! ```text
//! source -> lexer -> parser -> imports (the same for every imported file)
//!        -> semantic analysis -> ownership (affine) check, each file on its own
//!        -> all files as one program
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
#[cfg(feature = "cli")]
pub mod disk;
pub mod error;
#[cfg(feature = "cli")]
pub mod execution;
pub mod highlight;
pub mod lexer;
pub mod modules;
pub mod parser;
pub mod program;
#[cfg(feature = "cli")]
pub mod project;
pub mod promise;
pub mod qir;
#[cfg(feature = "cli")]
pub mod scaffold;
pub mod semantics;
#[cfg(feature = "cli")]
pub mod simulator;
pub mod statevector;
#[cfg(feature = "cli")]
pub mod update;

use ast::{Function, Program, Span};
use codegen::QASMGenerator;
use diagnostic::{Diagnostic, Phase, Sources};
use modules::{Files, Graph, NoFiles, Start};
use parser::Parser;
use promise::{PromiseCounts, PromiseReport};
use qir::analysis::QirAnalyzer;
use qir::builder::QirBuilder;
use qir::optimizer::QirOptimizer;
use qir::QirModule;
use semantics::ownership_checker::Effects;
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

/// What [`Compiler::build_files`] has done.
#[derive(Debug)]
pub struct Build {
    /// The files, for showing errors and warnings.
    pub sources: Sources,
    /// `None` stands for a file without `main` that is fine otherwise.
    pub result: Result<Option<CompilationResult>, Vec<Diagnostic>>,
    /// Non-fatal diagnostics, if there are no errors.
    pub warnings: Vec<Diagnostic>,
    /// How each promise turned out, except those of `std`. Empty if an error stops the build before.
    pub reports: Vec<PromiseReport>,
}

/// A program that passed every check except its promises.
struct Checked {
    graph: Graph,
    /// All files together.
    program: Program,
    ir: Option<QirModule>,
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
            "- Several files: `import`, `pub fn`, and the library `std` inside the compiler",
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
            "- Gates: h x y z s sdg t tdg sx p rx ry rz cx cy cz ch cp crx cry crz swap ccx cswap (`U` becomes p, ry, p)",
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
        Self::parse_file(source, 0)
    }

    /// `file` is the number of the file, as in [`Span::file`].
    fn parse_file(source: &str, file: usize) -> Result<Program, Vec<Diagnostic>> {
        let at = |line, column| Span {
            file,
            ..Span::new(line, column, 0, 0)
        };
        let (tokens, lex_errors) = lexer::lex(source);
        if !lex_errors.is_empty() {
            return Err(lex_errors
                .iter()
                .map(|e| Diagnostic::error(Phase::Lexer, &at(e.line, e.column), &e.message, e.hint))
                .collect());
        }

        let mut parser = Parser::new(tokens.into_iter(), source.to_string(), file);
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
        let start = Start::text("main.qc", source);
        let build = Self::build_files(start, &ONLY_TEXT, optimize, true);
        let result = build.result.and_then(|result| {
            let missing = || vec![Diagnostic::internal("Lowering error", "`main` is gone")];
            result.ok_or_else(missing)
        });
        (result, build.reports)
    }

    /// Compile a program with all files that it imports. If it does not `need_main`, a file with
    /// functions for other files is fine too.
    ///
    /// On failure, returns every diagnostic of the first failing phase.
    pub fn build_files(start: Start, files: &dyn Files, optimize: bool, need_main: bool) -> Build {
        let mut reports = Vec::new();
        let mut warnings = Vec::new();
        let (sources, graph) = modules::load(start, files);
        let result = graph
            .and_then(|graph| Self::check_circuit(graph, need_main))
            .and_then(|checked| {
                let graph = checked.graph.clone();
                let result = Self::finish(checked, optimize, &mut reports, &mut warnings);
                for report in &mut reports {
                    report.function = graph.restore(&report.function, report.span.file);
                }
                let restore = |d| graph.restore_names(d);
                warnings = std::mem::take(&mut warnings)
                    .into_iter()
                    .map(restore)
                    .collect();
                result.map_err(|errors| errors.into_iter().map(restore).collect())
            });
        let result = match result {
            Ok(result) => Ok(result.map(|result| CompilationResult {
                warnings: warnings.clone(),
                ..result
            })),
            Err(errors) => {
                warnings.clear();
                Err(errors)
            }
        };
        Build {
            sources,
            result,
            warnings,
            reports,
        }
    }

    /// The verified circuit of `main`, without a look at the promises. For simulation: a program
    /// with a broken promise still does something.
    pub fn circuit(source: &str) -> Result<QirModule, Vec<Diagnostic>> {
        Self::circuit_files(Start::text("main.qc", source), &ONLY_TEXT).1
    }

    /// Like [`Compiler::circuit`], with all files that the program imports.
    pub fn circuit_files(
        start: Start,
        files: &dyn Files,
    ) -> (Sources, Result<QirModule, Vec<Diagnostic>>) {
        let (sources, graph) = modules::load(start, files);
        let missing = || vec![Diagnostic::internal("Lowering error", "`main` is gone")];
        let module = graph
            .and_then(|graph| Self::check_circuit(graph, true))
            .and_then(|checked| checked.ir.ok_or_else(missing));
        (sources, module)
    }

    fn check_circuit(graph: Graph, need_main: bool) -> Result<Checked, Vec<Diagnostic>> {
        // 1-2. LEXING, PARSING AND IMPORTS (done by `modules::load`)
        let errors = graph.check_names();
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut warnings = Vec::new();
        Self::check_each_file(&graph, &mut warnings)?;

        // From here on, all files are one program, with other names for some functions.
        let program = graph.link();
        let restore = |errors: Vec<Diagnostic>| -> Vec<Diagnostic> {
            let errors = errors.into_iter();
            errors.map(|e| graph.restore_names(e)).collect()
        };

        // 5. QIR GENERATION
        let has_main = program.functions.iter().any(|f| f.name == "main");
        let mut ir = None;
        if has_main || need_main {
            let mut qir_builder = QirBuilder::new();
            let module = qir_builder.build_from_program(&program).map_err(restore)?;
            warnings.extend(restore(qir_builder.warnings().to_vec()));

            // 6. QIR VERIFICATION
            let mut verifier = QirAnalyzer::new();
            if !verifier.analyze_module(&module) {
                return Err(restore(verifier.get_errors().to_vec()));
            }
            ir = Some(module);
        }

        Ok(Checked {
            graph,
            program,
            ir,
            warnings,
        })
    }

    /// Types and ownership. A file is not looked at if one that it imports has errors, because the
    /// rest of its errors could come from there.
    fn check_each_file(
        graph: &Graph,
        warnings: &mut Vec<Diagnostic>,
    ) -> Result<(), Vec<Diagnostic>> {
        let modules = &graph.modules;
        let mut errors = Vec::new();
        let ready = |done: &[bool], file: usize| {
            let mut uses = modules[file].uses.iter();
            uses.all(|used| done[used.module])
        };

        // 3. SEMANTIC ANALYSIS (types, scopes)
        let mut types: Vec<Option<TypeRegistry>> = vec![None; modules.len()];
        let mut externals: Vec<Vec<Function>> = vec![Vec::new(); modules.len()];
        let mut done = vec![false; modules.len()];
        for file in graph.order.iter().copied() {
            if !ready(&done, file) {
                continue;
            }
            externals[file] = graph.externals(file, &types);
            let mut semantic_analyzer = SemanticAnalyzer::new();
            semantic_analyzer.set_externals(externals[file].clone());
            match semantic_analyzer.analyze_program(&modules[file].program) {
                Ok(()) => done[file] = true,
                Err(found) => errors.extend(found),
            }
            warnings.extend(semantic_analyzer.get_warnings().iter().cloned());
            types[file] = Some(semantic_analyzer.get_type_registry().clone());
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        // 4. AFFINE OWNERSHIP CHECK
        let mut effects: Vec<Effects> = vec![Effects::new(); modules.len()];
        done.fill(false);
        for file in graph.order.iter().copied() {
            if !ready(&done, file) {
                continue;
            }
            let mut ownership = OwnershipChecker::new();
            ownership.set_type_registry(types[file].clone().unwrap_or_default());
            let mut imported = Effects::new();
            for used in &modules[file].uses {
                for (name, effect) in &effects[used.module] {
                    imported.insert(format!("{}::{}", used.name, name), effect.clone());
                }
            }
            ownership.set_externals(&externals[file], imported);
            match ownership.check_program(&modules[file].program) {
                Ok(()) => done[file] = true,
                Err(found) => errors.extend(found),
            }
            // Only its own functions: nothing leaks out of a file.
            let own = ownership.effects().iter();
            let own = own.filter(|(name, _)| !name.contains("::"));
            effects[file] = own.map(|(n, e)| (n.clone(), e.clone())).collect();
        }
        match errors.is_empty() {
            true => Ok(()),
            false => Err(errors),
        }
    }

    fn finish(
        checked: Checked,
        optimize: bool,
        reports: &mut Vec<PromiseReport>,
        warnings: &mut Vec<Diagnostic>,
    ) -> Result<Option<CompilationResult>, Vec<Diagnostic>> {
        let Checked {
            graph,
            program,
            ir,
            warnings: found,
        } = checked;
        warnings.extend(found);

        // 7. PROMISES (before the optimizer, which removes gates on qubits that
        //    are never measured)
        // The promises of `std` were checked before this compiler was released.
        let types = TypeRegistry::of(&program);
        let wanted = |function: &Function| !graph.modules[function.span.file].library;
        promise::check_program(&program, &types, wanted, warnings, reports)?;
        let Some(mut qir_module) = ir else {
            return Ok(None);
        };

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

        Ok(Some(CompilationResult {
            qasm,
            stats,
            ir: qir_module,
            warnings: Vec::new(),
            promises: PromiseCounts::of(reports),
        }))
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

const ONLY_TEXT: NoFiles = NoFiles("This program");

fn texts(errors: Vec<Diagnostic>) -> Vec<String> {
    errors.iter().map(Diagnostic::to_string).collect()
}

impl Default for Compiler {
    fn default() -> Self {
        Self::new()
    }
}
