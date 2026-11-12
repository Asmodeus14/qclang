// compiler/src/bin/qclang.rs - the `qclang` command-line interface
use clap::{Parser, Subcommand, ValueEnum};
use colored::*;
use indicatif::{ProgressBar, ProgressStyle};
use qclang_compiler::{CompilationResult, CompileStats, Compiler};
use self_update::cargo_crate_version;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const APP_NAME: &str = "qclang";
const REPO_URL: &str = "https://github.com/Asmodeus14/qclang";

#[derive(Parser)]
#[command(name = APP_NAME)]
#[command(author = "QCLang Team")]
#[command(version = cargo_crate_version!())]
#[command(about = "QCLang compiler: affine-typed quantum programs to OpenQASM 2.0", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[arg(long, global = true, help = "Disable colored output")]
    no_color: bool,

    #[arg(short, long, global = true, help = "Verbose output")]
    verbose: bool,

    #[arg(long, global = true, help = "Silent mode (no banners, minimal output)")]
    silent: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Compile QCLang source files to OpenQASM 2.0
    #[command(arg_required_else_help = true)]
    Compile {
        /// Input QCLang files
        #[arg(required = true, num_args = 1..)]
        input: Vec<PathBuf>,

        /// Output directory (default: next to each input file)
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Output format
        #[arg(short = 'f', long, default_value = "qasm")]
        format: OutputFormat,

        /// Print the generated code
        #[arg(short, long)]
        show: bool,

        /// Enable optimizations (gate cancellation, dead-qubit elimination)
        #[arg(short = 'O', long)]
        optimize: bool,
    },

    /// Compile one file and print circuit statistics
    #[command(arg_required_else_help = true)]
    Run {
        /// Input QCLang file
        input: PathBuf,

        /// Also run the experimental local statevector simulator
        #[arg(long)]
        simulate: bool,

        /// Disable optimizations for this run
        #[arg(long)]
        no_opt: bool,
    },

    /// Compile every .qc file in a directory and compare with its .qasm file
    Test {
        /// Directory containing .qc files (default: ./tests)
        #[arg(default_value = "tests")]
        dir: PathBuf,

        /// Only run files whose name contains this pattern
        #[arg(short, long)]
        pattern: Option<String>,

        /// Write a JSON report to test_report.json
        #[arg(long)]
        report: bool,
    },

    /// Update qclang from GitHub Releases
    Update {
        /// Update to a specific release tag
        #[arg(short, long)]
        tag: Option<String>,

        /// Auto-select the latest version
        #[arg(long)]
        latest: bool,

        /// Force update even if already on the target version
        #[arg(short, long)]
        force: bool,
    },

    /// Show project information
    Info,

    /// Show what this build of the compiler supports
    Capabilities,

    /// Check files (lexing, parsing, types, ownership) without generating code
    Check {
        /// Input QCLang files
        #[arg(required = true, num_args = 1..)]
        input: Vec<PathBuf>,

        /// Print the AST of each file
        #[arg(long)]
        ast: bool,
    },

    /// Show compiler version
    Version,

    /// Measure compile time of a small built-in program
    Benchmark {
        /// Number of iterations
        #[arg(short, long, default_value_t = 1000)]
        iterations: usize,
    },

    /// Interactive mode: compile single-line `fn main() ...` programs
    Repl,
}

#[derive(ValueEnum, Clone, Debug, PartialEq)]
enum OutputFormat {
    /// OpenQASM 2.0 (.qasm)
    Qasm,
    /// Statistics, warnings and QASM as JSON (.json)
    Json,
    /// Both .qasm and .json
    Both,
    /// QCLang internal IR text dump (.qir.txt); not QIR-Alliance QIR
    Qir,
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    if cli.no_color {
        colored::control::set_override(false);
    }

    if !cli.silent && matches!(cli.command, Commands::Info | Commands::Version) {
        print_banner();
    }

    let ok = match cli.command {
        Commands::Compile {
            input,
            output,
            format,
            show,
            optimize,
        } => compile_files(
            input,
            output.as_deref(),
            format,
            show,
            optimize,
            cli.verbose,
            cli.silent,
        ),
        Commands::Run {
            input,
            simulate,
            no_opt,
        } => run_file(&input, simulate, !no_opt, cli.verbose),
        Commands::Test {
            dir,
            pattern,
            report,
        } => run_tests(&dir, pattern.as_deref(), report),
        Commands::Update { tag, latest, force } => {
            match handle_update_command(tag, latest, force) {
                Ok(()) => true,
                Err(e) => {
                    eprintln!("{} Update failed: {}", "[ERR]".red().bold(), e);

                    #[cfg(target_os = "linux")]
                    if e.to_string().contains("Permission denied") {
                        eprintln!(
                            "{} Hint: Run with sudo: `sudo qclang update`",
                            "[INFO]".blue().bold()
                        );
                    }

                    #[cfg(target_os = "windows")]
                    if e.to_string().contains("Access is denied") {
                        eprintln!("\n{}", "PERMISSION ERROR:".red().bold());
                        eprintln!("  Windows blocked the update because QCLang is installed in a protected folder.");
                        eprintln!("  Re-run `qclang update` from a terminal started with 'Run as Administrator'.");
                    }
                    false
                }
            }
        }
        Commands::Info => {
            show_info();
            true
        }
        Commands::Capabilities => {
            show_capabilities();
            true
        }
        Commands::Check { input, ast } => check_files(&input, ast),
        Commands::Version => {
            show_version(cli.verbose);
            true
        }
        Commands::Benchmark { iterations } => run_benchmark(iterations),
        Commands::Repl => start_repl().is_ok(),
    };

    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn print_banner() {
    let cat_art = format!(
        r#"
      /\_/\      Q U A N T U M   C A T
     ( o.o )     Schrödinger's Companion
      > ^ <      QCLang Compiler v{}
"#,
        qclang_compiler::VERSION
    );
    println!("{}", cat_art.cyan().bold());
}

fn show_info() {
    println!("{:<15} : {}", "Repository", REPO_URL.underline().blue());
    println!("{:<15} : {}", "Version", cargo_crate_version!().green());
    println!("{:<15} : {}", "Commit", qclang_compiler::git_commit_hash());
    println!("{:<15} : Apache-2.0", "License");
    println!(
        "{:<15} : {}-{}",
        "Host",
        std::env::consts::ARCH,
        std::env::consts::OS
    );
    println!("{:<15} : OpenQASM 2.0", "Target");
    println!(
        "{:<15} : Gate cancellation, dead-qubit elimination (with -O)",
        "Optimizations"
    );
    println!();
    println!("{}", "Description:".bold());
    println!("  QCLang is a quantum programming language with Rust-inspired syntax and");
    println!("  affine (use-at-most-once) checking of qubits. It compiles to OpenQASM 2.0.");
}

// ---------------- Update Logic ----------------

fn handle_update_command(
    tag: Option<String>,
    latest: bool,
    force: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(t) = tag {
        return perform_update(&t, force);
    }

    if latest {
        println!("{} Checking for latest release...", "[INFO]".blue().bold());
        let releases = fetch_releases()?;
        if let Some(latest_release) = releases.first() {
            return perform_update(&latest_release.tag_name, force);
        } else {
            return Err("No releases found on GitHub".into());
        }
    }

    // Interactive Mode
    println!("{} Fetching release history...", "[INFO]".blue().bold());
    let releases = fetch_releases()?;

    if releases.is_empty() {
        return Err("No releases found".into());
    }

    println!("\nAvailable Versions:");
    println!("{:-<50}", "-");
    println!("{:<5} | {:<20} | {:<10}", "Index", "Version", "Status");
    println!("{:-<50}", "-");

    let current_ver = format!("v{}", cargo_crate_version!());

    for (i, release) in releases.iter().enumerate() {
        let status = if release.tag_name == current_ver {
            "Current"
        } else {
            ""
        };
        println!(
            "{:<5} | {:<20} | {:<10}",
            i.to_string(),
            release.tag_name.green(),
            status.dimmed()
        );
    }
    println!("{:-<50}", "-");

    print!(
        "\nSelect version index (0-{}) [default: 0]: ",
        releases.len() - 1
    );
    io::stdout().flush()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input)?;

    let selection: usize = if input.trim().is_empty() {
        0
    } else {
        input.trim().parse().map_err(|_| "Invalid number")?
    };

    if selection >= releases.len() {
        return Err("Selection out of range".into());
    }

    let target_tag = &releases[selection].tag_name;
    perform_update(target_tag, force)
}

struct ReleaseInfo {
    tag_name: String,
}

fn fetch_releases() -> Result<Vec<ReleaseInfo>, Box<dyn std::error::Error>> {
    let releases = self_update::backends::github::ReleaseList::configure()
        .repo_owner("Asmodeus14")
        .repo_name("qclang")
        .build()?
        .fetch()?;

    Ok(releases
        .iter()
        .map(|r| ReleaseInfo {
            tag_name: format!("v{}", r.version.trim_start_matches('v')),
        })
        .collect())
}

fn perform_update(tag: &str, force: bool) -> Result<(), Box<dyn std::error::Error>> {
    let target_os = if cfg!(target_os = "windows") {
        "windows-x86_64"
    } else {
        "linux-x86_64"
    };
    let current_ver = cargo_crate_version!();

    let status = self_update::backends::github::Update::configure()
        .repo_owner("Asmodeus14")
        .repo_name("qclang")
        .bin_name("qclang")
        .show_download_progress(true)
        .current_version(current_ver)
        .target(target_os)
        .target_version_tag(tag)
        .build()?;

    let latest_version = status.target_version().unwrap_or_default();
    let current_tag = format!("v{}", current_ver);

    if !force
        && (latest_version == current_tag || latest_version == current_ver || current_tag == tag)
    {
        println!("{} Already on version {}", "[OK]".green().bold(), tag);
        return Ok(());
    }

    println!("{} Downloading {}...", "[INFO]".blue().bold(), tag);
    status.update()?;
    println!("{} Successfully updated to {}", "[OK]".green().bold(), tag);
    Ok(())
}

// ---------------- Compilation & Execution ----------------

fn json_report(file: &Path, res: &CompilationResult) -> serde_json::Value {
    serde_json::json!({
        "file": file.display().to_string(),
        "compiler_version": qclang_compiler::VERSION,
        "target": "OpenQASM 2.0",
        "stats": {
            "qubits": res.stats.qubits,
            "cbits": res.stats.cbits,
            "gates": res.stats.gates,
            "measurements": res.stats.measurements,
            "depth": res.stats.depth,
        },
        "warnings": res.warnings,
        "qasm": res.qasm,
    })
}

fn compile_files(
    inputs: Vec<PathBuf>,
    output_dir: Option<&Path>,
    format: OutputFormat,
    show: bool,
    optimize: bool,
    verbose: bool,
    silent: bool,
) -> bool {
    if !silent {
        let opt_msg = if optimize { "Enabled" } else { "Disabled" };
        println!(
            "{} Compilation started (Optimization: {})",
            "[INFO]".blue().bold(),
            opt_msg
        );
    }

    if let Some(dir) = output_dir {
        if let Err(e) = fs::create_dir_all(dir) {
            eprintln!(
                "{} Cannot create output directory {}: {}",
                "[ERR]".red().bold(),
                dir.display(),
                e
            );
            return false;
        }
    }

    let total_files = inputs.len();
    let mut success_count = 0;

    // The progress bar is hidden automatically when stderr is not a terminal.
    let pb = ProgressBar::new(total_files as u64);
    if let Ok(style) =
        ProgressStyle::with_template("{spinner:.cyan} [{bar:30.cyan/blue}] {pos}/{len} {msg}")
    {
        pb.set_style(style.progress_chars("█▓▒░"));
    }
    pb.enable_steady_tick(Duration::from_millis(100));

    for input_path in inputs {
        let file_name = input_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        pb.set_message(format!("Compiling {}", file_name));

        let source = match fs::read_to_string(&input_path) {
            Ok(s) => s,
            Err(e) => {
                pb.suspend(|| {
                    eprintln!(
                        "{} Failed to read {}: {}",
                        "[ERR]".red().bold(),
                        input_path.display(),
                        e
                    )
                });
                pb.inc(1);
                continue;
            }
        };

        match Compiler::compile_with_stats(&source, optimize) {
            Ok(res) => {
                let base = match output_dir {
                    Some(dir) => dir.join(&file_name),
                    None => input_path.clone(),
                };
                let mut outputs: Vec<(PathBuf, String)> = Vec::new();
                if matches!(format, OutputFormat::Qasm | OutputFormat::Both) {
                    outputs.push((base.with_extension("qasm"), res.qasm.clone()));
                }
                if matches!(format, OutputFormat::Json | OutputFormat::Both) {
                    let json = serde_json::to_string_pretty(&json_report(&input_path, &res))
                        .unwrap_or_default();
                    outputs.push((base.with_extension("json"), json + "\n"));
                }
                if format == OutputFormat::Qir {
                    outputs.push((base.with_extension("qir.txt"), res.ir.to_text()));
                }

                let mut write_ok = true;
                for (path, contents) in &outputs {
                    if let Err(e) = fs::write(path, contents) {
                        write_ok = false;
                        pb.suspend(|| {
                            eprintln!(
                                "{} Cannot write {}: {}",
                                "[ERR]".red().bold(),
                                path.display(),
                                e
                            )
                        });
                    }
                }
                if write_ok {
                    success_count += 1;
                }

                pb.suspend(|| {
                    for w in &res.warnings {
                        eprintln!("{} {}: {}", "[WARN]".yellow().bold(), file_name, w);
                    }
                    if show {
                        let (label, code) = if format == OutputFormat::Qir {
                            ("QCLang internal IR", res.ir.to_text())
                        } else {
                            ("Generated OpenQASM", res.qasm.clone())
                        };
                        show_generated_code(&code, label);
                    }
                    if verbose {
                        for (path, _) in &outputs {
                            println!("{} Wrote {}", "[OK]".green().bold(), path.display());
                        }
                        print_file_stats(&file_name, &res.stats);
                    }
                });
            }
            Err(errors) => {
                pb.suspend(|| {
                    eprintln!(
                        "{} Compilation failed: {}",
                        "[ERR]".red().bold(),
                        input_path.display()
                    );
                    print_errors(&errors);
                });
            }
        }
        pb.inc(1);
    }

    pb.finish_and_clear();

    if success_count == total_files {
        if !silent {
            println!("{} All files compiled successfully.", "[OK]".green().bold());
        }
        true
    } else {
        eprintln!(
            "{} Compiled {}/{} files.",
            "[ERR]".red().bold(),
            success_count,
            total_files
        );
        false
    }
}

fn run_file(input_path: &Path, simulate: bool, optimize: bool, verbose: bool) -> bool {
    println!(
        "{} Processing: {}",
        "[INFO]".blue().bold(),
        input_path.display()
    );

    let source = match fs::read_to_string(input_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "{} Failed to read {}: {}",
                "[ERR]".red().bold(),
                input_path.display(),
                e
            );
            return false;
        }
    };
    let start_time = Instant::now();
    let result = Compiler::compile_with_stats(&source, optimize);
    let elapsed = start_time.elapsed();

    let res = match result {
        Ok(res) => res,
        Err(errors) => {
            eprintln!("{} Compilation failed", "[ERR]".red().bold());
            print_errors(&errors);
            return false;
        }
    };

    for w in &res.warnings {
        eprintln!("{} {}", "[WARN]".yellow().bold(), w);
    }

    println!("{}", "Compilation Summary".bold().underline());
    println!("{:<15}: {}", "Status", "Success".green());
    println!("{:<15}: {:.4}s", "Time", elapsed.as_secs_f64());
    println!(
        "{:<15}: {}",
        "Optimization",
        if optimize { "Yes" } else { "No" }
    );
    println!("{:<15}: OpenQASM 2.0", "Output");
    println!();

    println!("{}", "Circuit Statistics".bold().underline());
    println!("{:<15}: {}", "Qubits", res.stats.qubits);
    println!("{:<15}: {}", "Classical bits", res.stats.cbits);
    println!("{:<15}: {}", "Gates", res.stats.gates);
    println!("{:<15}: {}", "Measurements", res.stats.measurements);
    println!("{:<15}: {}", "Depth", res.stats.depth);
    println!();

    let mut ok = true;
    if simulate {
        println!("{}", "Quantum Simulation (experimental)".bold().underline());
        let mut sim = qclang_compiler::simulator::Simulator::new();
        match sim.execute(&res.ir) {
            Ok(log) => {
                println!("{}", log);
                println!("{} Simulation finished.", "[OK]".green().bold());
            }
            Err(e) => {
                eprintln!("{} Simulation error: {}", "[ERR]".red().bold(), e);
                ok = false;
            }
        }
        println!();
    }

    let output_path = input_path.with_extension("qasm");
    if let Err(e) = fs::write(&output_path, &res.qasm) {
        eprintln!(
            "{} Cannot write {}: {}",
            "[ERR]".red().bold(),
            output_path.display(),
            e
        );
        return false;
    }
    println!(
        "{} Output written to {}",
        "[OK]".green().bold(),
        output_path.display()
    );

    if verbose {
        show_generated_code(&res.qasm, "Generated OpenQASM");
    }
    ok
}

fn show_version(verbose: bool) {
    println!("qclang {}", qclang_compiler::VERSION);
    if verbose {
        println!("Commit:  {}", qclang_compiler::git_commit_hash());
        println!("License: Apache-2.0");
    }
}

/// Run the front-end (lexing, parsing, type and ownership checks) on a source.
fn check_source(source: &str) -> Result<qclang_compiler::ast::Program, Vec<String>> {
    let (tokens, lex_errors) = qclang_compiler::lexer::lex(source);
    if !lex_errors.is_empty() {
        return Err(lex_errors
            .iter()
            .map(|e| format!("Lexical error at line {}", e))
            .collect());
    }
    let mut parser = qclang_compiler::parser::Parser::new(tokens.into_iter(), source.to_string());
    let program = parser.parse_program();
    if !parser.errors.is_empty() {
        return Err(parser
            .errors
            .iter()
            .map(|e| format!("Syntax error at line {}", e))
            .collect());
    }
    let mut analyzer = qclang_compiler::semantics::SemanticAnalyzer::new();
    if let Err(errors) = analyzer.analyze_program(&program) {
        return Err(errors.iter().map(|e| e.to_string()).collect());
    }
    let mut ownership = qclang_compiler::semantics::OwnershipChecker::new(source);
    ownership.set_type_registry(analyzer.get_type_registry().clone());
    if let Err(errors) = ownership.check_program(&program) {
        return Err(errors.iter().map(|e| e.to_string()).collect());
    }
    Ok(program)
}

fn check_files(inputs: &[PathBuf], show_ast: bool) -> bool {
    let mut error_count = 0;

    for input_path in inputs {
        let source = match fs::read_to_string(input_path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{} {}: {}", "[ERR]".red().bold(), input_path.display(), e);
                error_count += 1;
                continue;
            }
        };

        match check_source(&source) {
            Ok(program) => {
                println!("{} {}: OK", "[OK]".green().bold(), input_path.display());
                if show_ast {
                    println!("{:#?}", program);
                }
            }
            Err(errors) => {
                eprintln!("{} {}", "[ERR]".red().bold(), input_path.display());
                print_errors(&errors);
                error_count += 1;
            }
        }
    }

    error_count == 0
}

fn start_repl() -> io::Result<()> {
    print_banner();
    println!("Enter a complete program on one line, e.g.");
    println!("  fn main() -> int {{ qubit q = |0>; H(q); cbit r = measure(q); return 0; }}");
    println!("Type 'exit' to quit.");

    loop {
        print!("> ");
        io::stdout().flush()?;

        let mut input = String::new();
        if io::stdin().read_line(&mut input)? == 0 {
            break;
        }
        let input = input.trim();

        if input == "quit" || input == "exit" {
            break;
        }
        if input.is_empty() {
            continue;
        }

        match Compiler::compile_with_stats(input, false) {
            Ok(res) => {
                for w in &res.warnings {
                    println!("warning: {}", w);
                }
                println!("{}", res.qasm);
            }
            Err(e) => {
                for err in e {
                    println!("error: {}", err);
                }
            }
        }
    }
    Ok(())
}

/// Compile every `.qc` file in `dir` (with `-O` only for `*.O.qc` files) and compare the
/// output with the sibling `.qasm` file, if one exists. A `.qc` file whose
/// first line is `// expect-error: <text>` must instead fail with an error
/// containing `<text>`.
fn run_tests(dir: &Path, pattern: Option<&str>, report: bool) -> bool {
    let mut files: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|ext| ext == "qc"))
            .filter(|p| {
                pattern.is_none_or(|pat| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .contains(pat)
                })
            })
            .collect(),
        Err(e) => {
            eprintln!(
                "{} Cannot read test directory {}: {}",
                "[ERR]".red().bold(),
                dir.display(),
                e
            );
            return false;
        }
    };
    files.sort();

    println!(
        "{} Running {} test file(s) in {}",
        "[INFO]".blue().bold(),
        files.len(),
        dir.display()
    );
    println!("{:<32} | {:<6} | Detail", "Test", "Result");
    println!("{:-<70}", "-");

    let mut results = Vec::new();
    let mut failed = 0;
    for path in &files {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let (passed, detail) = run_one_test(path);
        if !passed {
            failed += 1;
        }
        let label = if passed { "PASS".green() } else { "FAIL".red() };
        println!("{:<32} | {:<6} | {}", name, label, detail);
        results.push(serde_json::json!({"file": name, "passed": passed, "detail": detail}));
    }
    println!("{:-<70}", "-");
    println!("{} passed, {} failed", files.len() - failed, failed);

    if report {
        let json = serde_json::json!({
            "compiler_version": qclang_compiler::VERSION,
            "directory": dir.display().to_string(),
            "passed": files.len() - failed,
            "failed": failed,
            "results": results,
        });
        match fs::write(
            "test_report.json",
            serde_json::to_string_pretty(&json).unwrap_or_default(),
        ) {
            Ok(()) => println!("Report written to test_report.json"),
            Err(e) => {
                eprintln!("{} Cannot write report: {}", "[ERR]".red().bold(), e);
                return false;
            }
        }
    }

    failed == 0 && !files.is_empty()
}

fn run_one_test(path: &Path) -> (bool, String) {
    let source = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => return (false, format!("cannot read: {}", e)),
    };
    let expected_error = source
        .lines()
        .next()
        .and_then(|l| l.trim().strip_prefix("// expect-error:"))
        .map(|s| s.trim().to_string());
    // Same convention as compiler/tests/golden.rs: `name.O.qc` compiles with -O.
    let optimize = path.to_string_lossy().ends_with(".O.qc");

    match (
        Compiler::compile_with_stats(&source, optimize),
        expected_error,
    ) {
        (Err(errors), Some(expected)) => {
            if errors.iter().any(|e| e.contains(&expected)) {
                (true, "rejected as expected".to_string())
            } else {
                (false, format!("wrong error: {}", errors.join(" | ")))
            }
        }
        (Ok(_), Some(expected)) => (
            false,
            format!("compiled, but expected error '{}'", expected),
        ),
        (Err(errors), None) => (false, errors.join(" | ")),
        (Ok(res), None) => {
            let golden = path.with_extension("qasm");
            match fs::read_to_string(&golden) {
                Ok(expected) if normalize(&expected) == normalize(&res.qasm) => {
                    (true, "matches .qasm".to_string())
                }
                Ok(_) => (false, format!("output differs from {}", golden.display())),
                Err(_) => (true, "compiled (no .qasm to compare)".to_string()),
            }
        }
    }
}

fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n").trim_end().to_string()
}

fn run_benchmark(iterations: usize) -> bool {
    let source =
        "fn main() -> int { qreg q[3] = |000>; H(q[0]); CNOT(q[0], q[1]); CNOT(q[1], q[2]); \
                  for i in range(0, 3) { let r: cbit = measure(q[i]); } return 0; }";

    if let Err(e) = Compiler::compile_with_stats(source, true) {
        eprintln!(
            "{} Benchmark program failed to compile:",
            "[ERR]".red().bold()
        );
        print_errors(&e);
        return false;
    }
    let iterations = iterations.max(1);
    println!(
        "{} Compiling a 3-qubit GHZ program {} times (with -O)...",
        "[INFO]".blue().bold(),
        iterations
    );

    for _ in 0..10 {
        let _ = Compiler::compile_with_stats(source, true);
    }

    let start = Instant::now();
    for _ in 0..iterations {
        let _ = Compiler::compile_with_stats(source, true);
    }
    let total_elapsed = start.elapsed();
    let avg = total_elapsed.as_secs_f64() * 1000.0 / iterations as f64;
    let ops_per_sec = iterations as f64 / total_elapsed.as_secs_f64();

    println!("\nBenchmark Results:");
    println!("{:-<50}", "-");
    println!("{:<20} : {:.4} ms", "Average Compile Time", avg);
    println!("{:<20} : {:.2} compiles/sec", "Throughput", ops_per_sec);
    println!(
        "{:<20} : {:.4} s",
        "Total Time",
        total_elapsed.as_secs_f64()
    );
    println!("{:-<50}", "-");
    true
}

fn show_capabilities() {
    println!("QCLang {} capabilities:", qclang_compiler::VERSION);
    for cap in Compiler::capabilities() {
        if cap.starts_with('•') {
            println!("  {}", cap);
        } else {
            println!("{}", cap.bold());
        }
    }
}

fn print_errors(errors: &[String]) {
    for e in errors {
        eprintln!("  - {}", e);
    }
}

fn show_generated_code(code: &str, label: &str) {
    println!("\n--- {} ---", label);
    for (i, line) in code.lines().enumerate() {
        println!("{:3} | {}", i + 1, line);
    }
    println!("----------------------\n");
}

fn print_file_stats(filename: &str, stats: &CompileStats) {
    println!(
        "Stats for {}: {} qubits, {} cbits, {} gates, {} measurements, depth {}",
        filename, stats.qubits, stats.cbits, stats.gates, stats.measurements, stats.depth
    );
}
