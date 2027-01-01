// compiler/src/bin/qclang.rs - the `qclang` command-line interface
//
// Results (generated code, statistics, counts, test tables) go to stdout.
// Everything else goes to stderr: progress, warnings and errors.
//
// Exit status: 0 success, 1 a program or an operation failed, 2 wrong usage,
// 101 a bug in the compiler.
use anstream::ColorChoice;
use clap::builder::styling::{AnsiColor, Styles};
use clap::error::ErrorKind as UsageError;
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use qclang_compiler::ast::Span;
use qclang_compiler::diagnostic::{plural, Diagnostic, Phase, Sources, BOLD, ERROR, GOOD, WARNING};
use qclang_compiler::disk::{from_here, Folder};
use qclang_compiler::execution::{self, ExecutionResult, Provider, RunRequest};
use qclang_compiler::project::{self, Output, Problem, Project};
use qclang_compiler::promise::{PromiseCounts, PromiseStatus};
use qclang_compiler::update::{self, Failure, GitHub};
use qclang_compiler::{scaffold, Build, CompilationResult, CompileStats, Compiler};
use self_update::version::bump_is_greater;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fmt::{Arguments, Display};
use std::fs;
use std::io::{self, BufRead, ErrorKind, IsTerminal, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const REPO_URL: &str = "https://github.com/Asmodeus14/qclang";

const STYLES: Styles = Styles::styled()
    .header(GOOD)
    .usage(GOOD)
    .literal(AnsiColor::Cyan.on_default().bold())
    .placeholder(AnsiColor::Cyan.on_default())
    .error(ERROR)
    .valid(GOOD)
    .invalid(WARNING);

const HELP: &str = "\
{about}

{usage-heading} {usage}

{all-args}

Run `qclang help <COMMAND>` for the options of a command.
";

#[derive(Parser)]
#[command(name = "qclang", bin_name = "qclang", version, styles = STYLES, help_template = HELP)]
#[command(about = "Compiles QCLang programs to OpenQASM 3 and checks what they promise")]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Print only warnings, errors and results
    #[arg(
        short,
        long,
        global = true,
        alias = "silent",
        conflicts_with = "verbose"
    )]
    quiet: bool,

    /// Print more details
    #[arg(short, long, global = true)]
    verbose: bool,

    /// Color the output: auto, always or never
    #[arg(
        long,
        global = true,
        value_name = "WHEN",
        default_value = "auto",
        hide_possible_values = true
    )]
    color: Color,

    /// The old way to write `--color=never`
    #[arg(long, global = true, hide = true)]
    no_color: bool,
}

#[derive(ValueEnum, Clone, Copy)]
#[value(rename_all = "lower")]
enum Color {
    Auto,
    Always,
    Never,
}

#[derive(Subcommand)]
enum Commands {
    /// Check programs and their promises, without writing files
    #[command(arg_required_else_help = true)]
    Check {
        /// QCLang files
        #[arg(required = true, value_name = "FILE")]
        input: Vec<PathBuf>,

        /// Print the syntax tree of each file
        #[arg(long)]
        ast: bool,

        /// Fail if a promise was not checked, for example because it is too large
        #[arg(long)]
        fail_on_unchecked: bool,
    },

    /// Compile programs to OpenQASM 3
    #[command(arg_required_else_help = true)]
    Compile {
        /// QCLang files
        #[arg(required = true, value_name = "FILE")]
        input: Vec<PathBuf>,

        /// Write to this directory instead of next to each file, and keep subdirectories
        #[arg(short, long, value_name = "DIR")]
        output: Option<PathBuf>,

        /// What to write: qasm, json, both, or qir (the compiler's own circuit format)
        #[arg(short, long, default_value = "qasm", hide_possible_values = true)]
        format: OutputFormat,

        /// Print the generated code to stdout
        #[arg(short, long)]
        show: bool,

        /// Cancel gates and remove qubits that do not affect the result
        #[arg(short = 'O', long)]
        optimize: bool,
    },

    /// Compile a program, print its size, and optionally execute it
    #[command(arg_required_else_help = true)]
    Run {
        /// QCLang file
        #[arg(value_name = "FILE")]
        input: PathBuf,

        /// Execute the circuit here
        #[arg(long)]
        provider: Option<Provider>,

        /// Device, as listed by `qclang backends` [default: chosen by the provider]
        #[arg(long, value_name = "BACKEND_NAME")]
        backend: Option<String>,

        /// How often to execute the circuit [default: 1024]
        #[arg(long, value_name = "N")]
        shots: Option<usize>,

        /// How hard Qiskit optimizes for the device, from 0 to 3 [default: 1]
        #[arg(long, value_name = "LEVEL", value_parser = clap::value_parser!(u8).range(0..=3))]
        optimization_level: Option<u8>,

        /// Submit the job and return; get the result later with `qclang job`
        #[arg(long)]
        no_wait: bool,

        /// Stop waiting after this many seconds; the job keeps running
        #[arg(long, value_name = "SECONDS", conflicts_with = "no_wait")]
        timeout: Option<u64>,

        /// Let IBM cancel the job after this many seconds of QPU time; the queue does not count
        #[arg(long, value_name = "SECONDS", value_parser = at_least_one)]
        max_execution_time: Option<usize>,

        /// Print each measurement of one simulated run
        #[arg(long)]
        simulate: bool,

        /// Do not optimize the circuit
        #[arg(long)]
        no_opt: bool,
    },

    /// Compile all programs in a directory and compare them with their .qasm files
    Test {
        /// Directory with .qc files
        #[arg(default_value = "tests")]
        dir: PathBuf,

        /// Only files whose name contains this text
        #[arg(short, long, value_name = "TEXT")]
        pattern: Option<String>,

        /// Write the results to test_report.json
        #[arg(long)]
        report: bool,

        /// Fail if a promise was not checked, for example because it is too large
        #[arg(long)]
        fail_on_unchecked: bool,
    },

    /// Make a new project: a folder with `qclang.toml` and a first program
    #[command(arg_required_else_help = true)]
    New {
        /// Its folder, which has to be new or empty
        #[arg(value_name = "PATH")]
        path: PathBuf,

        /// The name of the project [default: the name of the folder]
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },

    /// Compile the project around the current folder, and check its promises
    Build {
        /// Cancel gates and remove qubits that do not affect the result
        #[arg(short = 'O', long)]
        optimize: bool,

        /// Fail if a promise was not checked, for example because it is too large
        #[arg(long)]
        fail_on_unchecked: bool,
    },

    /// Compile programs as you type them, one per line
    Repl,

    /// Show which execution providers work on this computer
    Providers,

    /// List the devices of an execution provider
    Backends {
        /// Whose devices to list
        #[arg(long, default_value = "ibm")]
        provider: Provider,
    },

    /// Show the status and result of an IBM Quantum job
    #[command(arg_required_else_help = true)]
    Job {
        /// The id that `qclang run --provider ibm` printed
        job_id: String,
    },

    /// Show what this version supports
    Capabilities,

    /// Show version, license and platform
    Info,

    /// Show the version
    #[command(hide = true)]
    Version,

    /// Measure how fast a small program compiles
    Benchmark {
        /// How often to compile it
        #[arg(short, long, value_name = "N", default_value_t = 1000, value_parser = at_least_one)]
        iterations: usize,
    },

    /// Update qclang from GitHub Releases
    Update {
        /// Install this version
        #[arg(short, long, group = "which")]
        tag: Option<String>,

        /// Install the newest version, unless this one is newer
        #[arg(long, group = "which")]
        latest: bool,

        /// Do not ask before the program is replaced
        #[arg(short, long, requires = "which")]
        yes: bool,

        /// Install it even if it is the current one
        #[arg(short, long)]
        force: bool,
    },
}

#[derive(ValueEnum, Clone, Debug, PartialEq)]
enum OutputFormat {
    Qasm,
    // The OpenQASM with statistics, promises and warnings.
    Json,
    Both,
    // Written as `.qir.txt`; this is not QIR-Alliance QIR.
    Qir,
}

// ---------------------------------------------------------------- terminal

/// Print a line of a result.
macro_rules! out {
    ($($text:tt)*) => { print_result(format_args!($($text)*)) };
}

/// Print a line that is not a result.
macro_rules! note {
    ($($text:tt)*) => { print_note(format_args!($($text)*)) };
}

/// `anstream` decides about colours for each stream on its own.
fn print_result(text: Arguments) {
    match writeln!(anstream::stdout().lock(), "{}", text) {
        // Whoever reads this has seen enough, as in `qclang test | head`.
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            error(format!("cannot write to stdout: {}", e));
            std::process::exit(1);
        }
        _ => {}
    }
}

fn print_note(text: Arguments) {
    // There is no place left to report that this failed.
    let _ = writeln!(anstream::stderr().lock(), "{}", text);
}

fn error(text: impl Display) {
    note!("{ERROR}error{ERROR:#}{BOLD}: {text}{BOLD:#}");
}

fn warning(text: impl Display) {
    note!("{WARNING}warning{WARNING:#}{BOLD}: {text}{BOLD:#}");
}

fn hint(text: impl Display) {
    note!("  = {BOLD}hint:{BOLD:#} {text}");
}

/// How much to say.
#[derive(Clone, Copy)]
struct Ui {
    quiet: bool,
    verbose: bool,
}

impl Ui {
    /// `    Compiled bell.qc`
    fn status(self, verb: &str, text: impl Display) {
        if !self.quiet {
            note!("{GOOD}{verb:>12}{GOOD:#} {text}");
        }
    }
}

/// Show errors or warnings with the lines that they are about.
fn show_all(diagnostics: &[Diagnostic], sources: &Sources) {
    for diagnostic in diagnostics {
        note!("{}", sources.render(diagnostic));
    }
}

/// Several programs can import the same file. This tells which promises have been counted and
/// which warnings have been shown.
#[derive(Default)]
struct Seen(HashSet<(PathBuf, usize, usize, String)>);

impl Seen {
    /// Whether nothing with this text was at this place before.
    fn is_new(&mut self, sources: &Sources, span: &Span, text: &str) -> bool {
        let file = full_path(Path::new(&sources.file(span.file).name));
        self.0
            .insert((file, span.line, span.column, text.to_string()))
    }

    /// The promises that are new.
    fn count(&mut self, build: &Build) -> PromiseCounts {
        let mut counts = PromiseCounts::default();
        for report in &build.reports {
            if self.is_new(&build.sources, &report.span, "") {
                match report.status {
                    PromiseStatus::Kept => counts.kept += 1,
                    PromiseStatus::Unchecked => counts.unchecked += 1,
                    _ => {}
                }
            }
        }
        counts
    }

    /// The warnings that are new.
    fn warnings(&mut self, build: &Build) -> Vec<Diagnostic> {
        self.unseen(&build.warnings, &build.sources)
    }

    /// The errors to show. Those in `qclang.toml` concern every program of a project, and are
    /// shown for the first one.
    fn errors(&mut self, errors: &[Diagnostic], sources: &Sources) -> Vec<Diagnostic> {
        match in_project(errors) {
            true => self.unseen(errors, sources),
            false => errors.to_vec(),
        }
    }

    fn unseen(&mut self, all: &[Diagnostic], sources: &Sources) -> Vec<Diagnostic> {
        let new = all.iter().filter(|diagnostic| match &diagnostic.span {
            Some(span) => self.is_new(sources, span, &diagnostic.message),
            None => self
                .0
                .insert((PathBuf::new(), 0, 0, diagnostic.message.clone())),
        });
        new.cloned().collect()
    }
}

/// Whether the program was not even read, because its `qclang.toml` has these errors.
fn in_project(errors: &[Diagnostic]) -> bool {
    errors.iter().any(|error| error.phase == Phase::Project)
}

/// Read a program, or say why that is not possible.
fn read_source(path: &Path) -> Option<String> {
    let failure = match fs::read_to_string(path) {
        Ok(source) => return Some(source),
        Err(e) => e,
    };
    let file = path.display();
    if path.is_dir() {
        error(format!("cannot read `{file}`: it is a directory"));
        hint("name the files, or use `qclang test` for all programs in a directory");
        return None;
    }
    match failure.kind() {
        ErrorKind::NotFound => error(format!("cannot read `{file}`: no such file")),
        ErrorKind::InvalidData => {
            error(format!("cannot read `{file}`: it is not UTF-8 text"));
            hint("save the file as UTF-8");
        }
        _ => error(format!("cannot read `{file}`: {failure}")),
    }
    None
}

/// Whether an output can have this name. It comes from the program, so a link there can be a
/// surprise.
fn is_no_link(output: &Path) -> bool {
    let link = "remove it. The output would go to the file that it leads to";
    project::refuse_link(output, link).map_err(refused).is_ok()
}

fn write_file(path: &Path, contents: impl AsRef<[u8]>) -> bool {
    if !is_no_link(path) {
        return false;
    }
    match fs::write(path, contents) {
        Ok(()) => true,
        Err(e) => {
            error(format!("cannot write `{}`: {}", path.display(), e));
            false
        }
    }
}

fn refused((reason, why): project::Refused) {
    error(reason);
    why.iter().for_each(hint);
}

fn create_dir(dir: &Path) -> bool {
    match fs::create_dir_all(dir) {
        Ok(()) => true,
        Err(e) => {
            error(format!("cannot create `{}`: {}", dir.display(), e));
            false
        }
    }
}

/// Compile a file with everything that it imports.
fn compile(path: &Path, source: &str, optimize: bool, need_main: bool) -> Build {
    let name = path.display().to_string();
    match Folder::of(path) {
        Ok(folder) => {
            let start = folder.start(&name, source);
            Compiler::build_files(start, &folder, optimize, need_main)
        }
        Err(problem) => problem.build(&name, source),
    }
}

/// Like [`compile`], and show the warnings or errors. `None` if there are errors.
fn build(
    path: &Path,
    source: &str,
    optimize: bool,
    need_main: bool,
    seen: &mut Seen,
) -> Option<Build> {
    let build = compile(path, source, optimize, need_main);
    match &build.result {
        Ok(_) => {
            show_all(&seen.warnings(&build), &build.sources);
            Some(build)
        }
        Err(errors) => {
            show_all(&seen.errors(errors, &build.sources), &build.sources);
            let place = match (in_project(errors), build.sources.files().last()) {
                (true, Some(project)) => format!(" in `{}`", project.name),
                _ => String::new(),
            };
            error(format!(
                "could not compile `{}` due to {}{place}",
                path.display(),
                plural(errors.len(), "error")
            ));
            None
        }
    }
}

// -------------------------------------------------------------------- main

/// `--color` also applies to the messages of the argument parser itself.
fn set_color(mut args: impl Iterator<Item = OsString>) {
    while let Some(arg) = args.next() {
        let value = match arg.to_str() {
            Some("--") => return,
            Some("--no-color") => Some("never".to_string()),
            Some("--color") => args.next().and_then(|v| v.into_string().ok()),
            Some(arg) => arg.strip_prefix("--color=").map(String::from),
            None => None,
        };
        match value.as_deref() {
            Some("always") => ColorChoice::Always.write_global(),
            Some("never") => ColorChoice::Never.write_global(),
            _ => {}
        }
    }
}

fn main() -> ExitCode {
    set_color(std::env::args_os().skip(1));
    std::panic::set_hook(Box::new(|info| {
        note!("{ERROR}error[internal]{ERROR:#}{BOLD}: the compiler crashed: {info}{BOLD:#}");
        hint(format!(
            "this is a bug in the compiler. Please report it with the source file: {REPO_URL}/issues"
        ));
    }));

    // Inlining nested calls recurses further than the 1 MB stack that Windows
    // gives the main thread.
    let cli = std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(run_cli)
        .expect("cannot start the compiler thread");
    cli.join().unwrap_or(ExitCode::from(101))
}

fn run_cli() -> ExitCode {
    let cli = Cli::parse();
    match cli.color {
        _ if cli.no_color => ColorChoice::Never.write_global(),
        Color::Auto => ColorChoice::Auto.write_global(),
        Color::Always => ColorChoice::Always.write_global(),
        Color::Never => ColorChoice::Never.write_global(),
    }
    let ui = Ui {
        quiet: cli.quiet,
        verbose: cli.verbose,
    };

    let ok = match cli.command {
        Commands::Check {
            input,
            ast,
            fail_on_unchecked,
        } => check_files(ui, &input, ast, fail_on_unchecked),
        Commands::Compile {
            input,
            output,
            format,
            show,
            optimize,
        } => compile_files(ui, &input, output.as_deref(), &format, show, optimize),
        Commands::Run {
            input,
            simulate,
            no_opt,
            provider,
            backend,
            shots,
            optimization_level,
            no_wait,
            timeout,
            max_execution_time,
        } => {
            check_run_options(
                provider,
                &[
                    ("--shots", shots.is_some()),
                    ("--backend", backend.is_some()),
                    ("--optimization-level", optimization_level.is_some()),
                    ("--no-wait", no_wait),
                    ("--timeout", timeout.is_some()),
                    (MAX_EXECUTION_TIME, max_execution_time.is_some()),
                ],
            );
            let request = provider.map(|provider| RunRequest {
                provider,
                backend,
                shots: shots.unwrap_or(1024),
                optimization_level: optimization_level.unwrap_or(1),
                wait: !no_wait,
                timeout_secs: timeout.unwrap_or(0),
                max_execution_secs: max_execution_time,
            });
            run_file(ui, &input, simulate, !no_opt, request.as_ref())
        }
        Commands::Test {
            dir,
            pattern,
            report,
            fail_on_unchecked,
        } => run_tests(ui, &dir, pattern.as_deref(), report, fail_on_unchecked),
        Commands::New { path, name } => new_project(ui, &path, name),
        Commands::Build {
            optimize,
            fail_on_unchecked,
        } => build_project(ui, optimize, fail_on_unchecked).is_some(),
        Commands::Repl => start_repl(),
        Commands::Providers => show_providers(),
        Commands::Backends { provider } => show_backends(provider),
        Commands::Job { job_id } => show_job(&job_id),
        Commands::Capabilities => {
            show_capabilities();
            true
        }
        Commands::Info => {
            show_info();
            true
        }
        Commands::Version => {
            out!("qclang {}", qclang_compiler::VERSION);
            if ui.verbose {
                show_facts(&[
                    ("commit", &qclang_compiler::git_commit_hash()),
                    ("license", &"Apache-2.0"),
                ]);
            }
            true
        }
        Commands::Benchmark { iterations } => run_benchmark(ui, iterations),
        Commands::Update {
            tag,
            latest,
            yes,
            force,
        } => match update(ui, tag, latest, yes, force) {
            Ok(()) => true,
            Err(Failure { reason, hints, .. }) => {
                error(format!("cannot update: {reason}"));
                hints.iter().for_each(hint);
                false
            }
        },
    };

    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn at_least_one(text: &str) -> Result<usize, String> {
    match text.parse() {
        Ok(0) => Err("it must be at least 1".to_string()),
        Ok(n) => Ok(n),
        Err(e) => Err(format!("{e}")),
    }
}

const MAX_EXECUTION_TIME: &str = "--max-execution-time";

/// Stop if `run` got options, given as name and "is it there", that would do nothing.
fn check_run_options(provider: Option<Provider>, options: &[(&str, bool)]) {
    let is_used = |name: &str| match provider {
        None => false,
        // The simulators have no devices and no jobs.
        Some(Provider::Local | Provider::QiskitSim) => name == "--shots",
        // Only the service measures and limits the time on the device.
        Some(Provider::IbmFake) => name != MAX_EXECUTION_TIME,
        Some(Provider::Ibm) => true,
    };
    let ignored: Vec<String> = options
        .iter()
        .filter(|(name, given)| *given && !is_used(name))
        .map(|(name, _)| format!("`{name}`"))
        .collect();
    if ignored.is_empty() {
        return;
    }
    let message = format!(
        "{} {} no effect {}",
        ignored.join(", "),
        if ignored.len() == 1 { "has" } else { "have" },
        match provider {
            Some(provider) => format!("with `--provider {}`", provider.name()),
            None => "without `--provider`".to_string(),
        }
    );
    let mut command = Cli::command();
    command.build();
    let run = command.find_subcommand_mut("run").expect("`run` exists");
    run.error(UsageError::ArgumentConflict, message).exit()
}

/// Named values, one per line and lined up.
fn show_facts(facts: &[(&str, &dyn Display)]) {
    let width = facts.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    for (name, value) in facts {
        out!("{name:width$}  {value}");
    }
}

fn show_info() {
    out!("qclang {}", qclang_compiler::VERSION);
    let host = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
    show_facts(&[
        ("commit", &qclang_compiler::git_commit_hash()),
        ("license", &"Apache-2.0"),
        ("host", &host),
        ("output", &"OpenQASM 3"),
        ("repository", &REPO_URL),
    ]);
}

fn show_capabilities() {
    for line in Compiler::capabilities() {
        match line.strip_prefix("- ") {
            Some(item) => out!("  {item}"),
            None => out!("{BOLD}{line}{BOLD:#}"),
        }
    }
}

// ------------------------------------------------------------------ update

fn update(
    ui: Ui,
    tag: Option<String>,
    latest: bool,
    yes: bool,
    force: bool,
) -> Result<(), Failure> {
    let program = std::env::current_exe()?;
    update::check_not_from_pip(&program)?;
    let current = format!("v{}", qclang_compiler::VERSION);
    let up_to_date = |tag: &str| {
        ui.status("Finished", format!("{tag} is already installed"));
        update::remove_leftovers(&program);
        Ok(())
    };

    let tag = tag.map(|tag| update::version_tag(&tag)).transpose()?;
    if tag.as_ref() == Some(&current) && !force {
        return up_to_date(&current);
    }
    let github = GitHub::new(move |why| ui.status("Retrying", why))?;
    let mut ask = !yes;
    let release = if let Some(tag) = tag {
        ui.status("Fetching", format!("release {tag}"));
        github.release(&tag)?
    } else {
        ui.status("Fetching", "the list of releases");
        let mut releases = github.releases()?;
        let tags: Vec<String> = releases.iter().map(|r| r.tag.clone()).collect();
        let index = if latest {
            let Some(index) = newest_update(&tags, &current)? else {
                ui.status("Finished", format!("{current} is newer than every release"));
                return Ok(());
            };
            index
        } else {
            for (i, tag) in tags.iter().enumerate() {
                let mark = if *tag == current { " (installed)" } else { "" };
                out!("{i:>3}  {tag}{mark}");
            }
            ask = false;
            match question("Install which one? [none]")? {
                Some(text) if !text.is_empty() => text
                    .parse()
                    .ok()
                    .filter(|i| *i < tags.len())
                    .ok_or_else(|| format!("there is no release number {text}"))?,
                answer => return no_update(ui, answer),
            }
        };
        releases.swap_remove(index)
    };

    let tag = &release.tag;
    if *tag == current && !force {
        return up_to_date(tag);
    }
    release.check()?;
    if ask {
        let program = program.display();
        match question(&format!("Replace {program} ({current}) with {tag}? [y/N]"))? {
            Some(text) if is_yes(&text) => {}
            answer => return no_update(ui, answer),
        }
    }
    ui.status("Downloading", tag);
    let (_dir, new) = github.download(&release)?;
    ui.status("Verified", "its SHA-256 checksum");
    update::remove_leftovers(&program);
    update::replace(&program, &new)?;
    ui.status("Installed", tag);
    Ok(())
}

/// Ask on stderr, also with `--quiet`. `None` if there is nobody to answer.
fn question(text: &str) -> io::Result<Option<String>> {
    let mut terminal = anstream::stderr().lock();
    write!(terminal, "{BOLD}{text}{BOLD:#} ")?;
    terminal.flush()?;
    let answer = read_answer(&mut io::stdin().lock())?;
    // Only a person at a terminal has pressed Enter there.
    if answer.is_none() || !io::stdin().is_terminal() {
        writeln!(terminal)?;
    }
    Ok(answer)
}

/// One line without the spaces around it, or `None` at the end of the input.
fn read_answer(input: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut line = String::new();
    let end = input.read_line(&mut line)? == 0;
    Ok((!end).then(|| line.trim().to_string()))
}

fn is_yes(answer: &str) -> bool {
    ["y", "yes"].contains(&answer.to_lowercase().as_str())
}

fn no_update(ui: Ui, answer: Option<String>) -> Result<(), Failure> {
    if answer.is_some() {
        ui.status("Cancelled", "nothing was changed");
    } else {
        warning("nothing was changed, because nobody answered the question");
        hint("`qclang update --latest --yes` installs the newest release without asking");
    }
    Ok(())
}

/// The release with the highest version. GitHub lists them by date.
fn newest_release(releases: &[String]) -> Result<&str, String> {
    let mut newest = releases.first().ok_or("there are no releases on GitHub")?;
    for release in releases {
        if is_newer(release, newest)? {
            newest = release;
        }
    }
    Ok(newest)
}

/// Which release `--latest` installs: the newest, but never one that is older than `current`.
fn newest_update(releases: &[String], current: &str) -> Result<Option<usize>, String> {
    let newest = newest_release(releases)?;
    if is_newer(current, newest)? {
        return Ok(None);
    }
    Ok(releases.iter().position(|release| release == newest))
}

/// Is version `a` higher than version `b`? Both may start with `v`.
fn is_newer(a: &str, b: &str) -> Result<bool, String> {
    let number = |version: &str| version.trim_start_matches('v').to_string();
    bump_is_greater(&number(b), &number(a))
        .map_err(|e| format!("cannot compare the versions {a} and {b}: {e}"))
}

// ------------------------------------------------------- check and compile

/// What happened to all files of one command.
struct Summary {
    start: Instant,
    files: usize,
    failed: usize,
    promises: PromiseCounts,
    fail_on_unchecked: bool,
    seen: Seen,
}

impl Summary {
    fn new(files: usize) -> Self {
        Self {
            start: Instant::now(),
            files,
            failed: 0,
            promises: PromiseCounts::default(),
            fail_on_unchecked: false,
            seen: Seen::default(),
        }
    }

    fn add(&mut self, build: &Build) {
        let promises = self.seen.count(build);
        self.promises.kept += promises.kept;
        self.promises.unchecked += promises.unchecked;
    }

    /// The errors of this file have been shown.
    fn fail(&mut self) {
        self.failed += 1;
        if self.files > 1 {
            note!("");
        }
    }

    /// The last line. Returns whether everything went well.
    fn finish(self, ui: Ui) -> bool {
        let accepted = accept_unchecked(self.promises, self.fail_on_unchecked);
        if self.failed > 0 {
            // For a single file, its own error has said so.
            if self.files > 1 {
                error(format!("{} of {} files failed", self.failed, self.files));
            }
            return false;
        }
        if !accepted {
            return false;
        }
        let promises = match self.promises.to_string() {
            text if text.is_empty() => text,
            text => format!(", {text}"),
        };
        ui.status(
            "Finished",
            format!(
                "{} in {}{}",
                plural(self.files, "file"),
                seconds(self.start.elapsed()),
                promises
            ),
        );
        true
    }
}

/// Whether promises that were not checked are fine. If they are not, say so.
fn accept_unchecked(promises: PromiseCounts, fail_on_unchecked: bool) -> bool {
    let accepted = promises.unchecked == 0 || !fail_on_unchecked;
    if !accepted {
        let count = plural(promises.unchecked, "promise");
        error(format!(
            "{count} not checked, and `--fail-on-unchecked` is set"
        ));
    }
    accepted
}

fn seconds(time: Duration) -> String {
    format!("{:.2}s", time.as_secs_f64())
}

/// Run the whole compiler on each file, exactly as `compile` does, without writing output.
fn check_files(ui: Ui, inputs: &[PathBuf], show_ast: bool, fail_on_unchecked: bool) -> bool {
    let mut summary = Summary {
        fail_on_unchecked,
        ..Summary::new(inputs.len())
    };
    for path in inputs {
        let Some(source) = read_source(path) else {
            summary.fail();
            continue;
        };
        match build(path, &source, false, false, &mut summary.seen) {
            Some(build) => {
                let note = match build.result {
                    Ok(None) => " (no `main`)",
                    _ => "",
                };
                ui.status("Checked", format!("{}{note}", path.display()));
                summary.add(&build);
            }
            None => summary.fail(),
        }
        if show_ast {
            // Syntax errors were reported above; there is no tree to print then.
            if let Ok(program) = Compiler::parse_source(&source) {
                out!("{program:#?}");
            }
        }
    }
    summary.finish(ui)
}

fn compile_files(
    ui: Ui,
    inputs: &[PathBuf],
    output_dir: Option<&Path>,
    format: &OutputFormat,
    show: bool,
    optimize: bool,
) -> bool {
    // Before the first file is written.
    let Some(bases) = output_bases(inputs, output_dir, format) else {
        return false;
    };
    if let Some(dir) = output_dir {
        let link = "name the folder that it leads to";
        if project::refuse_link(dir, link).map_err(refused).is_err() || !create_dir(dir) {
            return false;
        }
    }

    let mut summary = Summary::new(inputs.len());
    for (path, base) in inputs.iter().zip(&bases) {
        let done = read_source(path).and_then(|source| {
            let mut build = build(path, &source, optimize, true, &mut summary.seen)?;
            let res = std::mem::replace(&mut build.result, Ok(None)).ok()??;
            if output_dir.is_some() && !base.parent().is_none_or(create_dir) {
                return None;
            }
            let outputs = outputs(path, base, format, &build.sources, &res);
            let written = outputs.iter().all(|(path, text)| write_file(path, text));
            written.then_some((build, res, outputs))
        });
        let Some((build, res, outputs)) = done else {
            summary.fail();
            continue;
        };
        summary.add(&build);

        let names = outputs.iter().map(|(path, _)| path.display().to_string());
        let names = names.collect::<Vec<_>>().join(", ");
        ui.status("Compiled", format!("{} -> {}", path.display(), names));
        if ui.verbose {
            note!("{:>12} {}", "", stats_line(&res.stats));
        }
        if show {
            show_code(&match format {
                OutputFormat::Qir => res.ir.to_text(),
                _ => res.qasm,
            });
        }
    }
    summary.finish(ui)
}

/// Where the output of each program goes, still with the extension of the program: next to
/// it, or into `output_dir` with the directories below the common one of all programs.
/// `None`, after an error, if two programs would write the same file.
fn output_bases(
    inputs: &[PathBuf],
    output_dir: Option<&Path>,
    format: &OutputFormat,
) -> Option<Vec<PathBuf>> {
    let files: Vec<PathBuf> = inputs.iter().map(|path| full_path(path)).collect();

    // Two different files never get the same directory and name below, so it is enough to
    // look at the files themselves.
    let extension = match format {
        OutputFormat::Qasm | OutputFormat::Both => "qasm",
        OutputFormat::Json => "json",
        OutputFormat::Qir => "qir.txt",
    };
    let mut writers = HashMap::new();
    let mut unique = true;
    for (i, file) in files.iter().enumerate() {
        let first = *writers
            .entry(names(&file.with_extension(extension)))
            .or_insert(i);
        if first == i {
            continue;
        }
        unique = false;
        error(format!(
            "`{}` and `{}` would write the same `.{extension}` file",
            inputs[first].display(),
            inputs[i].display()
        ));
        hint(if files[first] == *file {
            "name each file once"
        } else if names(&files[first]) == names(file) {
            "names that differ only in upper and lower case are one file on Windows and macOS"
        } else {
            "rename one of them, or compile them one at a time into different directories"
        });
    }
    if !unique {
        return None;
    }

    let Some(dir) = output_dir else {
        return Some(inputs.to_vec());
    };
    let parent = |file: &Path| names(file.parent().unwrap_or(file));
    let mut common = parent(files.first()?);
    for file in &files {
        let same = common
            .iter()
            .zip(&parent(file))
            .take_while(|(a, b)| a == b)
            .count();
        common.truncate(same);
    }
    if common.is_empty() {
        error("files on different drives have no common directory, which `-o` needs");
        hint("compile the files of each drive on their own");
        return None;
    }
    let below = |file: &PathBuf| file.components().skip(common.len()).collect::<PathBuf>();
    Some(files.iter().map(|file| dir.join(below(file))).collect())
}

/// The path from the root, without `.` and `..`. It does not have to exist.
fn full_path(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut full = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                full.pop();
            }
            part => full.push(part),
        }
    }
    full
}

/// The parts of a path, for comparing. Upper and lower case count as the same everywhere, so
/// that a command does not lose a file on another system.
fn names(path: &Path) -> Vec<String> {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

/// The files to write for one program.
fn outputs(
    input: &Path,
    base: &Path,
    format: &OutputFormat,
    sources: &Sources,
    res: &CompilationResult,
) -> Vec<(PathBuf, String)> {
    let mut outputs = Vec::new();
    if matches!(format, OutputFormat::Qasm | OutputFormat::Both) {
        outputs.push((base.with_extension("qasm"), res.qasm.clone()));
    }
    if matches!(format, OutputFormat::Json | OutputFormat::Both) {
        let json = json_report(input, sources, res);
        let json = serde_json::to_string_pretty(&json).unwrap_or_default();
        outputs.push((base.with_extension("json"), json + "\n"));
    }
    if *format == OutputFormat::Qir {
        outputs.push((base.with_extension("qir.txt"), res.ir.to_text()));
    }
    outputs
}

fn json_report(file: &Path, sources: &Sources, res: &CompilationResult) -> serde_json::Value {
    let warnings: Vec<String> = res.warnings.iter().map(|w| sources.text(w)).collect();
    serde_json::json!({
        "file": file.display().to_string(),
        "compiler_version": qclang_compiler::VERSION,
        "target": "OpenQASM 3",
        "stats": {
            "qubits": res.stats.qubits,
            "cbits": res.stats.cbits,
            "gates": res.stats.gates,
            "measurements": res.stats.measurements,
            "depth": res.stats.depth,
        },
        "promises": {
            "kept": res.promises.kept,
            "unchecked": res.promises.unchecked,
        },
        "warnings": warnings,
        "qasm": res.qasm,
    })
}

fn stats_line(stats: &CompileStats) -> String {
    format!(
        "{}, {}, {}, {}, depth {}",
        plural(stats.qubits, "qubit"),
        plural(stats.cbits, "classical bit"),
        plural(stats.gates, "gate"),
        plural(stats.measurements, "measurement"),
        stats.depth
    )
}

/// Exactly the generated code, so that it can be piped into a file.
fn show_code(code: &str) {
    out!("{}", code.trim_end());
}

// ----------------------------------------------------------------- projects

fn new_project(ui: Ui, path: &Path, name: Option<String>) -> bool {
    // `.` and `..` have a name only in the full path.
    let full = full_path(path);
    let folder = path.file_name().or(full.file_name());
    let Some(name) = name.or(folder.map(|name| name.to_string_lossy().into_owned())) else {
        error(format!("`{}` has no name for the project", path.display()));
        hint("choose one with `--name <NAME>`");
        return false;
    };
    if let Err((reason, why)) = scaffold::create(path, &name) {
        error(reason);
        hint(why);
        return false;
    }
    ui.status(
        "Created",
        format!("project `{name}`. Run `qclang build` in its folder"),
    );
    true
}

/// Compile the `main` of the project around the current folder. `None`, after an error, if
/// there is no new output. There is no old one then either, unless `qclang.toml` has a mistake or
/// something else is in its place.
fn build_project(ui: Ui, optimize: bool, fail_on_unchecked: bool) -> Option<()> {
    let here = match fs::canonicalize(".") {
        Ok(here) => here,
        Err(e) => {
            error(format!("cannot open the current folder: {e}"));
            return None;
        }
    };
    let project = match Project::around(&here) {
        Ok(Some(project)) => project,
        Ok(None) => {
            let (file, here) = (project::FILE, full_path(Path::new(".")));
            error(format!(
                "cannot find a `{file}` in `{}` or in a folder above it",
                here.display()
            ));
            hint("`qclang new <PATH>` makes a project. For a single file, use `qclang compile`");
            return None;
        }
        Err(problem) => return wrong_project(problem),
    };
    let output = Output::clear(&project).map_err(refused).ok()?;
    let main = match project.main() {
        Ok(main) => main,
        Err(problem) => return wrong_project(problem),
    };

    let mut summary = Summary {
        fail_on_unchecked,
        ..Summary::new(1)
    };
    let path = from_here(&here, &project, main);
    let source = read_source(&path)?;
    let build = build(&path, &source, optimize, true, &mut summary.seen)?;
    summary.add(&build);
    let res = build.result.ok()??;
    if !accept_unchecked(summary.promises, fail_on_unchecked) {
        return None;
    }
    output.write(&res.qasm).map_err(refused).ok()?;

    let written = format!("{}/{}.qasm", Output::FOLDER, project.name);
    let written = from_here(&here, &project, &written);
    ui.status(
        "Compiled",
        format!("{} -> {}", path.display(), written.display()),
    );
    if ui.verbose {
        note!("{:>12} {}", "", stats_line(&res.stats));
    }
    summary.finish(ui).then_some(())
}

/// Show what is wrong in `qclang.toml`.
fn wrong_project(problem: Problem) -> Option<()> {
    let file = problem.file.clone();
    // No program has been read yet.
    let Build {
        sources, result, ..
    } = problem.build("", "");
    let errors = result.err().unwrap_or_default();
    show_all(&errors, &sources);
    error(format!(
        "could not build the project due to {} in `{file}`",
        plural(errors.len(), "error")
    ));
    None
}

// --------------------------------------------------------------------- run

fn run_file(
    ui: Ui,
    path: &Path,
    simulate: bool,
    optimize: bool,
    request: Option<&RunRequest>,
) -> bool {
    let Some(source) = read_source(path) else {
        return false;
    };
    let built = build(path, &source, optimize, true, &mut Seen::default());
    let Some(res) = built.and_then(|build| build.result.ok().flatten()) else {
        return false;
    };
    let output = path.with_extension("qasm");
    if !write_file(&output, &res.qasm) {
        return false;
    }
    let promises = match res.promises.to_string() {
        text if text.is_empty() => text,
        text => format!(" ({text})"),
    };
    ui.status(
        "Compiled",
        format!("{} -> {}{}", path.display(), output.display(), promises),
    );
    if ui.verbose {
        show_code(&res.qasm);
        out!("");
    }
    show_facts(&[
        ("qubits", &res.stats.qubits),
        ("classical bits", &res.stats.cbits),
        ("gates", &res.stats.gates),
        ("measurements", &res.stats.measurements),
        ("depth", &res.stats.depth),
    ]);

    if simulate {
        let mut sim = qclang_compiler::simulator::Simulator::new();
        match sim.execute(&res.ir) {
            Ok(log) => out!("\n{}", log.trim_end()),
            Err(e) => {
                error(format!("cannot simulate `{}`: {}", path.display(), e));
                return false;
            }
        }
    }
    request.is_none_or(|request| run_on_provider(ui, path, &res, request))
}

/// Execute a compiled program on a provider, print and save the result.
fn run_on_provider(ui: Ui, path: &Path, res: &CompilationResult, request: &RunRequest) -> bool {
    // Before the job, which can cost QPU time. The folder is there: it has the `.qasm` file.
    let counts = path.with_extension("counts.json");
    if !is_no_link(&counts) {
        return false;
    }
    let (name, shots) = (request.provider.name(), plural(request.shots, "shot"));
    if request.provider.is_hardware() {
        ui.status("Submitting", format!("to IBM Quantum hardware ({shots}). This uses the QPU time of your account, and queues can be long"));
    } else {
        ui.status("Running", format!("on {name} ({shots})"));
    }
    let result = match execution::execute(&res.qasm, &res.ir, request) {
        Ok(result) => result,
        Err(e) => {
            error(format!("cannot run on {name}: {e}"));
            return false;
        }
    };
    out!("");
    print_execution(&result);
    let json = serde_json::to_string_pretty(&result.raw).unwrap_or_default();
    if !write_file(&counts, json + "\n") {
        return false;
    }
    ui.status("Saved", counts.display());
    succeeded(&result)
}

fn succeeded(result: &ExecutionResult) -> bool {
    if result.failed() {
        let status = &result.status;
        error(match result.error_message() {
            Some(reason) => format!("the job ended with status {status}: {reason}"),
            None => format!("the job ended with status {status}"),
        });
    }
    !result.failed()
}

/// Print an execution result: provider, job, status and a counts histogram.
fn print_execution(result: &ExecutionResult) {
    let mut facts: Vec<(&str, &dyn Display)> =
        vec![("provider", &result.provider), ("backend", &result.backend)];
    if let Some(id) = &result.job_id {
        facts.push(("job", id));
    }
    facts.push(("status", &result.status));
    let device = result.raw.get("transpiled").map(|t| {
        format!(
            "depth {} after transpilation, operations {}",
            t["depth"], t["ops"]
        )
    });
    if let Some(device) = &device {
        facts.push(("device circuit", device));
    }
    show_facts(&facts);

    let Some(counts) = &result.counts else {
        if let (Some(id), false) = (&result.job_id, result.failed()) {
            note!("The result is not ready yet. Get it later with `qclang job {id}`");
        }
        return;
    };
    let total: usize = counts.values().sum();
    let mut rows: Vec<(&String, &usize)> = counts.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let width = rows.iter().map(|(k, _)| k.len()).max().unwrap_or(4).max(4);
    out!(
        "\n{:<width$}  {:>7}  {:>6}   (bit order: last ... first)",
        "bits",
        "count",
        "prob"
    );
    for (bits, n) in rows {
        let p = *n as f64 / total.max(1) as f64;
        let bar = "█".repeat((p * 40.0).round() as usize);
        let row = format!("{bits:<width$}  {n:>7}  {p:>6.3}   {bar}");
        out!("{}", row.trim_end());
    }
}

fn show_job(job_id: &str) -> bool {
    match execution::job_status(job_id) {
        Ok(result) => {
            print_execution(&result);
            succeeded(&result)
        }
        Err(e) => {
            error(format!("cannot look up job {job_id}: {e}"));
            false
        }
    }
}

fn show_backends(provider: Provider) -> bool {
    let list = match execution::list_backends(provider) {
        Ok(list) => list,
        Err(e) => {
            error(format!("cannot list the devices: {e}"));
            return false;
        }
    };
    out!("{:<24} {:>7} {:>13}", "backend", "qubits", "pending jobs");
    for b in list {
        let field = |k: &str| match &b[k] {
            serde_json::Value::Null => "-".to_string(),
            serde_json::Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        out!(
            "{:<24} {:>7} {:>13}",
            field("name"),
            field("qubits"),
            field("pending_jobs")
        );
    }
    true
}

fn show_providers() -> bool {
    let line = |name: &str, ok: bool, detail: &str| {
        let (style, status) = if ok {
            (GOOD, "available")
        } else {
            (WARNING, "unavailable")
        };
        out!("{name:<12} {style}{status:<11}{style:#}  {detail}");
    };
    line("local", true, "built-in statevector simulator");
    let report = match execution::doctor() {
        Ok(r) => r,
        Err(e) => {
            for p in ["qiskit-sim", "ibm-fake", "ibm"] {
                line(p, false, "needs Python with Qiskit");
            }
            warning(e);
            return true;
        }
    };
    let has = |k: &str| report[k].is_string();
    let version = |k: &str| report[k].as_str().unwrap_or("").to_string();
    // `pip install` command for the packages a provider still needs, if any.
    // Every provider reads OpenQASM 3 through qiskit-qasm3-import.
    let install = |extra: &[&str]| {
        let missing: Vec<String> = ["qiskit", "qiskit_qasm3_import"]
            .iter()
            .chain(extra)
            .filter(|m| !has(m))
            .map(|m| m.replace('_', "-"))
            .collect();
        (!missing.is_empty()).then(|| format!("pip install {}", missing.join(" ")))
    };
    let sim_missing = install(&[]);
    line(
        "qiskit-sim",
        sim_missing.is_none(),
        &sim_missing.unwrap_or_else(|| format!("ideal simulation, qiskit {}", version("qiskit"))),
    );
    let fake_missing = install(&["qiskit_ibm_runtime", "qiskit_aer"]);
    line(
        "ibm-fake",
        fake_missing.is_none(),
        &fake_missing.unwrap_or_else(|| "noisy local models of IBM devices".to_string()),
    );
    let ibm_missing = install(&["qiskit_ibm_runtime"]);
    line(
        "ibm",
        ibm_missing.is_none() && has("ibm_credentials"),
        &if let Some(command) = ibm_missing {
            command
        } else if !has("ibm_credentials") {
            "no IBM Quantum credentials found (see docs/runtime/ibm-quantum.md)".to_string()
        } else {
            format!(
                "real hardware; credentials from {}",
                version("ibm_credentials")
            )
        },
    );
    out!(
        "\nPython: {} {}",
        execution::python_command(),
        version("python")
    );
    true
}

// -------------------------------------------------------------------- repl

/// Ends well if the input is typed; a script fails if one of its programs does.
fn start_repl() -> bool {
    let typed = io::stdin().is_terminal();
    if typed {
        note!("Type a program on one line, or `exit` to leave. For example:");
        note!("  fn main() -> int {{ qubit q = |0>; H(q); cbit r = measure(q); return 0; }}");
    }
    let mut ok = true;
    loop {
        if typed {
            print!("> ");
            let _ = io::stdout().flush();
        }
        let mut input = String::new();
        match io::stdin().read_line(&mut input) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => {
                error(format!("cannot read the input: {e}"));
                return false;
            }
        }
        match input.trim() {
            "" => {}
            "quit" | "exit" => break,
            program => {
                let sources = Sources::single("repl", program);
                match Compiler::build(program, false) {
                    Ok(res) => {
                        show_all(&res.warnings, &sources);
                        show_code(&res.qasm);
                    }
                    Err(errors) => {
                        show_all(&errors, &sources);
                        ok = false;
                    }
                }
            }
        }
    }
    ok || typed
}

// -------------------------------------------------------------------- test

/// Compile every `.qc` file in `dir` (with `-O` only for `*.O.qc` files) and compare the
/// output with the sibling `.qasm` file, if one exists. A `.qc` file whose
/// first line is `// expect-error: <text>` must instead fail with an error
/// containing `<text>`. A file without `main` has functions for other files,
/// and is only checked.
fn run_tests(
    ui: Ui,
    dir: &Path,
    pattern: Option<&str>,
    report: bool,
    fail_on_unchecked: bool,
) -> bool {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            error(match e.kind() {
                ErrorKind::NotFound => {
                    format!("cannot read `{}`: no such directory", dir.display())
                }
                _ => format!("cannot read `{}`: {}", dir.display(), e),
            });
            hint("name a directory with .qc files, as in `qclang test examples`");
            return false;
        }
    };
    let name = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        name.to_string_lossy().to_string()
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "qc"))
        .filter(|p| pattern.is_none_or(|text| name(p).contains(text)))
        .collect();
    files.sort();
    if files.is_empty() {
        let which = pattern.map_or(String::new(), |p| format!(" whose name contains '{p}'"));
        error(format!("no .qc files{} in `{}`", which, dir.display()));
        return false;
    }

    ui.status(
        "Testing",
        format!("{} in {}", plural(files.len(), "program"), dir.display()),
    );
    let width = files.iter().map(|p| name(p).chars().count()).max();
    let width = width.unwrap_or(0);
    let mut results = Vec::new();
    let mut tests = Vec::new();
    let mut promises = PromiseCounts::default();
    let mut seen = Seen::default();
    for path in &files {
        let test = run_one_test(path, &mut seen);
        if !test.passed || !ui.quiet {
            let (style, word) = if test.passed {
                (GOOD, "pass")
            } else {
                (ERROR, "FAIL")
            };
            let name = name(path);
            out!("{style}{word}{style:#}  {name:width$}  {}", test.detail);
        }
        results.push(serde_json::json!({
            "file": name(path),
            "passed": test.passed,
            "detail": test.detail,
            "errors": test.errors.iter().map(|e| test.sources.text(e)).collect::<Vec<_>>(),
        }));
        promises.kept += test.promises.kept;
        promises.unchecked += test.promises.unchecked;
        tests.push(test);
    }

    let passed = tests.iter().filter(|test| test.passed).count();
    let failed = tests.len() - passed;
    let table = failed > 0 || !ui.quiet;
    let silent = |test: &TestResult| test.warnings.is_empty() && test.errors.is_empty();
    if table && !tests.iter().all(silent) {
        note!("");
    }
    for test in &tests {
        show_all(&test.warnings, &test.sources);
        show_all(&seen.errors(&test.errors, &test.sources), &test.sources);
    }
    let accepted = accept_unchecked(promises, fail_on_unchecked);
    if table || !accepted {
        let not_checked = match promises.unchecked {
            0 => String::new(),
            n => format!(", {} not checked", plural(n, "promise")),
        };
        out!("\n{passed} passed, {failed} failed{not_checked}");
    }

    if report {
        let json = serde_json::json!({
            "compiler_version": qclang_compiler::VERSION,
            "directory": dir.display().to_string(),
            "passed": passed,
            "failed": failed,
            "promises": {
                "kept": promises.kept,
                "unchecked": promises.unchecked,
            },
            "results": results,
        });
        let json = serde_json::to_string_pretty(&json).unwrap_or_default();
        if !write_file(Path::new("test_report.json"), json + "\n") {
            return false;
        }
        ui.status("Wrote", "test_report.json");
    }
    failed == 0 && accepted
}

struct TestResult {
    passed: bool,
    detail: String,
    sources: Sources,
    /// What to show if the test failed.
    errors: Vec<Diagnostic>,
    /// Without those in files that an earlier test has imported.
    promises: PromiseCounts,
    /// One for each promise that was not checked. `check` shows all warnings.
    warnings: Vec<Diagnostic>,
}

fn run_one_test(path: &Path, seen: &mut Seen) -> TestResult {
    let source = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            return TestResult {
                passed: false,
                detail: format!("cannot read it: {e}"),
                sources: Sources::single(&path.display().to_string(), ""),
                errors: Vec::new(),
                promises: PromiseCounts::default(),
                warnings: Vec::new(),
            }
        }
    };
    let first = source.lines().next().unwrap_or("").trim();
    let expected = first.strip_prefix("// expect-error:").map(str::trim);
    // Same convention as compiler/tests/golden.rs: `name.O.qc` compiles with -O.
    let optimize = path.to_string_lossy().ends_with(".O.qc");

    let built = compile(path, &source, optimize, expected.is_some());
    let (promises, mut warnings) = match &built.result {
        Ok(_) => (seen.count(&built), seen.warnings(&built)),
        Err(_) => Default::default(),
    };
    warnings.retain(|warning| warning.phase == Phase::Promise);

    let sources = built.sources;
    let golden = path.with_extension("qasm");
    let file = golden.file_name().unwrap_or_default().to_string_lossy();
    let (passed, detail, errors) = match (built.result, expected) {
        (Err(errors), _) if in_project(&errors) => {
            let count = plural(errors.len(), "error");
            (false, format!("its `qclang.toml` has {count}"), errors)
        }
        (Err(errors), Some(expected)) => {
            // Errors are shown without a capital letter, so do not insist on one.
            let wanted = expected.to_lowercase();
            let found = |e: &Diagnostic| sources.text(e).to_lowercase().contains(&wanted);
            if errors.iter().any(found) {
                (true, "rejected as expected".to_string(), Vec::new())
            } else {
                (false, format!("no error contains '{expected}'"), errors)
            }
        }
        (Ok(_), Some(expected)) => (
            false,
            format!("compiled, but an error with '{expected}' was expected"),
            Vec::new(),
        ),
        (Err(errors), None) => {
            let count = plural(errors.len(), "error");
            (false, format!("does not compile ({count})"), errors)
        }
        (Ok(None), None) if golden.exists() => (
            false,
            format!("has no `main` to compare with {file}"),
            Vec::new(),
        ),
        (Ok(None), None) => (true, "checked (no `main`)".to_string(), Vec::new()),
        (Ok(Some(res)), None) => match fs::read_to_string(&golden) {
            Ok(expected) if normalize(&expected) == normalize(&res.qasm) => {
                (true, format!("matches {file}"), Vec::new())
            }
            Ok(_) => (false, format!("differs from {file}"), Vec::new()),
            Err(_) => (true, format!("compiles (there is no {file})"), Vec::new()),
        },
    };
    TestResult {
        passed,
        detail,
        sources,
        errors,
        promises,
        warnings,
    }
}

fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n").trim_end().to_string()
}

// --------------------------------------------------------------- benchmark

fn run_benchmark(ui: Ui, iterations: usize) -> bool {
    let source =
        "fn main() -> int { qreg q[3] = |000>; H(q[0]); CNOT(q[0], q[1]); CNOT(q[1], q[2]); \
                  for i in range(0, 3) { let r: cbit = measure(q[i]); } return 0; }";
    if let Err(errors) = Compiler::build(source, true) {
        show_all(&errors, &Sources::single("benchmark", source));
        return false;
    }
    ui.status(
        "Measuring",
        format!("a 3-qubit GHZ program, optimized, compiled {iterations} times"),
    );
    for _ in 0..10 {
        let _ = Compiler::build(source, true);
    }
    let start = Instant::now();
    for _ in 0..iterations {
        let _ = Compiler::build(source, true);
    }
    let total = start.elapsed().as_secs_f64();
    show_facts(&[
        (
            "average",
            &format!("{:.4} ms", total * 1000.0 / iterations as f64),
        ),
        (
            "throughput",
            &format!("{:.0} programs per second", iterations as f64 / total),
        ),
        ("total", &format!("{:.2} s", total)),
    ]);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(list: &[&str]) -> Vec<String> {
        list.iter().map(|tag| tag.to_string()).collect()
    }

    #[test]
    fn only_yes_means_yes() {
        let answer = |mut text: &[u8]| read_answer(&mut text).unwrap();
        for text in ["y\n", "Y\r\n", " yes \n", "YES"] {
            assert!(is_yes(&answer(text.as_bytes()).unwrap()), "{text:?}");
        }
        for text in ["\n", "\r\n", "n\n", "no\n", "yy\n", "yes please\n", "0\n"] {
            assert!(!is_yes(&answer(text.as_bytes()).unwrap()), "{text:?}");
        }
        assert_eq!(answer(b""), None);
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert_eq!(is_newer("v0.10.0", "v0.9.9"), Ok(true));
        assert_eq!(is_newer("0.2.2", "v0.2.1"), Ok(true));
        assert_eq!(is_newer("0.2.2", "v0.2.2"), Ok(false));
        assert_eq!(is_newer("0.3.0-rc.1", "0.3.0"), Ok(false));
        assert!(is_newer("nightly", "0.2.2").is_err());
    }

    #[test]
    fn the_newest_release_has_the_highest_version() {
        // v0.2.10 was not published last.
        let releases = tags(&["v0.1.9", "v0.2.9", "v0.2.10", "v0.2.1"]);
        assert_eq!(newest_release(&releases), Ok("v0.2.10"));
        assert!(newest_release(&[]).is_err());
        assert!(newest_release(&tags(&["v0.2.1", "nightly"])).is_err());
    }

    // Regression: `update --latest` replaced 0.2.2, built from source, with v0.2.1.
    #[test]
    fn update_never_installs_an_older_release() {
        let releases = tags(&["v0.1.9", "v0.2.1", "v0.2.0"]);
        assert_eq!(newest_update(&releases, "v0.2.2"), Ok(None));
        assert_eq!(newest_update(&releases, "v0.2.1"), Ok(Some(1)));
        assert_eq!(newest_update(&releases, "v0.2.0"), Ok(Some(1)));
    }
}
