//! `qclang.toml`, the file that describes a project.
//!
//! ```toml
//! [project]
//! name = "repetition"
//! version = "0.1.0"
//! ```
//!
//! A program belongs to the nearest `qclang.toml` in its own folder or in one above it. The folder
//! of that file is then the root folder of its imports, as [`crate::modules`] describes it.
//!
//! The file only describes. It has no commands and no options, so a project from somebody else
//! runs nothing and changes no setting. A key that nothing would use is an error.

use crate::ast::Span;
use crate::diagnostic::{closest, Diagnostic, Phase, SourceFile, Sources};
use crate::disk::{below, plain};
use crate::Build;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use toml_span::value::{Table, Value, ValueInner};

pub const FILE: &str = "qclang.toml";

/// Far more than a project needs.
const MAX_BYTES: u64 = 1024 * 1024;

/// The keys of `[project]`, each with an example for messages.
const KEYS: [(&str, &str); 2] = [("name", "repetition"), ("version", "0.1.0")];

fn example(key: &str) -> Option<&'static str> {
    KEYS.iter().find(|(name, _)| *name == key).map(|(_, e)| *e)
}

/// What `qclang.toml` says.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    /// The folder of the file, from [`fs::canonicalize`].
    pub folder: PathBuf,
    /// The full path of the file, for messages.
    pub file: String,
    pub name: String,
    pub version: Option<String>,
}

/// Why `qclang.toml` cannot be used.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// The full path of the file.
    pub file: String,
    /// Empty if it could not be read.
    pub text: String,
    /// In the order of the file.
    pub errors: Vec<Diagnostic>,
}

impl Problem {
    /// The answer for each program of the project. `name` and `text` are those of the program.
    pub fn build(self, name: &str, text: &str) -> Build {
        let mut sources = Sources::single(name, text);
        let number = sources.add(SourceFile {
            name: self.file,
            text: self.text,
            imported: None,
            manifest: true,
        });
        let mut errors = self.errors;
        for error in &mut errors {
            let places = error.related.iter_mut().map(|(span, _)| span);
            for span in error.span.iter_mut().chain(places) {
                span.file = number;
            }
        }
        Build {
            sources,
            result: Err(errors),
            warnings: Vec::new(),
            reports: Vec::new(),
        }
    }
}

impl Project {
    /// The project of the programs in a folder, which comes from [`fs::canonicalize`].
    pub fn around(folder: &Path) -> Result<Option<Self>, Problem> {
        for folder in folder.ancestors() {
            match fs::symlink_metadata(folder.join(FILE)) {
                Ok(_) => return Self::read(folder).map(Some),
                Err(error) => match error.kind() {
                    ErrorKind::NotFound => {}
                    // Whether there is a project here cannot be known. Without one, the program
                    // can import less, and never more than the owner of this folder wants.
                    ErrorKind::PermissionDenied => return Ok(None),
                    _ => return Err(unreadable(folder, &error.to_string(), CHECK_ACCESS)),
                },
            }
        }
        Ok(None)
    }

    fn read(folder: &Path) -> Result<Self, Problem> {
        let text = text(folder)?;
        let file = path_of(folder, FILE);
        match parse(&text) {
            Ok((name, version)) => Ok(Self {
                folder: folder.to_path_buf(),
                file,
                name,
                version,
            }),
            Err(errors) => Err(Problem { file, text, errors }),
        }
    }
}

// ------------------------------------------------------------------- the file on the disk

const CHECK_ACCESS: &str = "Check whether other programs can open the file";

fn path_of(folder: &Path, name: &str) -> String {
    plain(&folder.join(name)).display().to_string()
}

/// The problem of a file that has no text to point at.
fn whole_file(folder: &Path, message: String, hint: &str) -> Problem {
    let error = Diagnostic {
        span: None,
        ..Diagnostic::error(Phase::Project, &Span::default(), message, hint)
    };
    Problem {
        file: path_of(folder, FILE),
        text: String::new(),
        errors: vec![error],
    }
}

fn unreadable(folder: &Path, reason: &str, hint: &str) -> Problem {
    let file = path_of(folder, FILE);
    whole_file(folder, format!("Cannot read `{file}`: {reason}"), hint)
}

/// The name of the file on the disk, if it is not spelled right. Windows finds `QCLang.toml` too.
fn other_spelling(folder: &Path) -> Option<String> {
    let names = fs::read_dir(folder).ok()?;
    let names = names.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
    let same: Vec<String> = names.filter(|n| n.to_lowercase() == FILE).collect();
    match same.iter().any(|name| name == FILE) {
        true => None,
        false => same.into_iter().next(),
    }
}

fn text(folder: &Path) -> Result<String, Problem> {
    let wrong = |reason: &str, hint: &str| Err(unreadable(folder, reason, hint));
    if let Some(name) = other_spelling(folder) {
        let file = path_of(folder, &name);
        let hint = "Rename it. On Linux, a file with another spelling is not found";
        return Err(whole_file(
            folder,
            format!("`{file}` has to be spelled `{FILE}`"),
            hint,
        ));
    }

    // A link to another place could show a line of any file in an error message. Whether there is
    // a file at the other end is not told either.
    let path = folder.join(FILE);
    let is_link = fs::symlink_metadata(&path).is_ok_and(|kind| kind.is_symlink());
    let real = match fs::canonicalize(&path) {
        Ok(real) if below(folder, &real).is_some() => real,
        Err(error) if !is_link => return wrong(&error.to_string(), CHECK_ACCESS),
        _ => {
            return wrong(
                "it is a link that does not lead to a file in its own folder",
                "Put a normal file in its place",
            )
        }
    };
    let not_a_file = "A project is described by a text file with this name. Rename this one";
    match fs::metadata(&real) {
        Ok(kind) if kind.is_dir() => return wrong("it is a folder", not_a_file),
        Ok(kind) if !kind.is_file() => return wrong("it is not a normal file", not_a_file),
        Ok(_) => {}
        Err(error) => return wrong(&error.to_string(), CHECK_ACCESS),
    }

    let mut bytes = Vec::new();
    let file = File::open(&real);
    // One byte more tells whether the file goes on.
    let read = file.and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes));
    if let Err(error) = read {
        return wrong(&error.to_string(), CHECK_ACCESS);
    }
    if bytes.len() as u64 > MAX_BYTES {
        return wrong(
            "it is larger than 1 MiB",
            "It only has the name and the version of the project",
        );
    }
    match String::from_utf8(bytes) {
        // Some editors put an invisible mark at the start.
        Ok(text) => Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()),
        Err(_) => wrong("it is not UTF-8 text", "Save the file as UTF-8"),
    }
}

// ---------------------------------------------------------------------------- its content

/// The name and the version of the project.
fn parse(text: &str) -> Result<(String, Option<String>), Vec<Diagnostic>> {
    let file = toml_span::parse(text).map_err(|error| vec![broken(text, &error)])?;
    let mut check = Check {
        text,
        errors: Vec::new(),
    };
    let found = check.file(&file);
    let mut errors = check.errors;
    match found {
        Some(found) if errors.is_empty() => Ok(found),
        _ => {
            // The parser sorts the keys by name.
            errors.sort_by_key(|error| error.span.as_ref().map(|span| span.start));
            Err(errors)
        }
    }
}

/// The error for a text that is not TOML.
fn broken(text: &str, error: &toml_span::Error) -> Diagnostic {
    use toml_span::ErrorKind::*;
    let twice = |key: &str, first| {
        let message = format!("`{key}` is there twice");
        problem(text, error.span, message, "Remove one of the two").relate(
            &place(text, first),
            "first one",
            "",
        )
    };
    if let Some(better) = without_quotes(text, error) {
        return better;
    }
    let hint = "The file has the line `[project]`, and lines such as `name = \"repetition\"`";
    match &error.kind {
        DuplicateKey { key, first } => twice(key, *first),
        DuplicateTable { name, first } => twice(name, *first),
        // For these, only the start of the place is right.
        Wanted { .. } | Unexpected(_) | UnexpectedEof => {
            let start = error.span.start;
            let one = toml_span::Span::new(start, start.saturating_add(1));
            problem(text, one, sentence(error), hint)
        }
        _ => problem(text, error.span, sentence(error), hint),
    }
}

/// The error for `version = 0.1.0`, which is not even TOML. The parser sees two numbers in it.
fn without_quotes(text: &str, error: &toml_span::Error) -> Option<Diagnostic> {
    let at = place(text, error.span).start;
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = text[start..].lines().next()?;
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    let example = example(key)?;
    let written = value.split('#').next()?.trim();
    if written.is_empty() || written.starts_with(['"', '\'']) {
        return None;
    }
    let start = start + line.len() - value.trim_start().len();
    let span = toml_span::Span::new(start, start + written.len());
    let message = format!("`{key}` has to be text in quotes");
    let hint = format!("Write `{key} = \"{example}\"`");
    Some(problem(text, span, message, hint))
}

fn sentence(error: &toml_span::Error) -> String {
    if let toml_span::ErrorKind::UnexpectedEof = error.kind {
        return "The file ends too early".to_string();
    }
    let mut text = error.to_string();
    if let toml_span::ErrorKind::Wanted { found: "eof", .. } = error.kind {
        text = text.replace("found eof", "found the end of the file");
    }
    let mut chars = text.chars();
    let first = chars.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}

fn problem(
    text: &str,
    span: toml_span::Span,
    message: impl Into<String>,
    hint: impl Into<String>,
) -> Diagnostic {
    Diagnostic::error(Phase::Project, &place(text, span), message, hint)
}

/// A place in the file. The parser counts bytes, and a place could end inside a character.
fn place(text: &str, span: toml_span::Span) -> Span {
    let mut start = span.start.min(text.len());
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    let before = &text[..start];
    let line = before.rfind('\n').map_or(0, |i| i + 1);
    Span::new(
        before.matches('\n').count() + 1,
        before[line..].chars().count() + 1,
        start,
        span.end.max(start),
    )
}

struct Check<'a> {
    text: &'a str,
    errors: Vec<Diagnostic>,
}

impl Check<'_> {
    fn add(&mut self, span: toml_span::Span, message: impl Into<String>, hint: impl Into<String>) {
        self.errors.push(problem(self.text, span, message, hint));
    }

    fn file(&mut self, file: &Value) -> Option<(String, Option<String>)> {
        let tables = file.as_table()?;
        for key in tables.keys() {
            let name = key.name.as_ref();
            if name == "project" || self.is_planned(name, key.span) {
                continue;
            }
            if example(name).is_some() {
                self.add(
                    key.span,
                    format!("`{name}` has to stand below `[project]`"),
                    "Write `[project]` in the line above it",
                );
            } else {
                let hint = match closest(name, ["project"]) {
                    Some(similar) => format!("Did you mean `{similar}`?"),
                    None => "There is only the table `[project]`".to_string(),
                };
                self.add(key.span, format!("Unknown key `{name}`"), hint);
            }
        }
        let Some((key, project)) = tables.get_key_value("project") else {
            // Not in addition to what is wrong above.
            if self.errors.is_empty() {
                let hint = "Write `[project]`, and `name = \"repetition\"` below it";
                self.add(toml_span::Span::new(0, 0), "`[project]` is missing", hint);
            }
            return None;
        };
        let Some(table) = project.as_table() else {
            let message = format!("`project` has to be a table, not {}", kind(project));
            let hint = "Write `[project]` in a line of its own";
            self.add(key.span, message, hint);
            return None;
        };
        self.project(key.span, table)
    }

    fn project(
        &mut self,
        header: toml_span::Span,
        table: &Table,
    ) -> Option<(String, Option<String>)> {
        let before = self.errors.len();
        for key in table.keys() {
            let name = key.name.as_ref();
            if example(name).is_some() || self.is_planned(name, key.span) {
                continue;
            }
            let keys = KEYS.map(|(key, _)| key);
            let hint = match closest(name, keys) {
                Some(similar) => format!("Did you mean `{similar}`?"),
                None => format!("`[project]` has: {}", keys.join(", ")),
            };
            self.add(key.span, format!("Unknown key `{name}`"), hint);
        }
        let name = self.name(table);
        let version = self.version(table);
        if name.is_none() && self.errors.len() == before {
            let hint = "Write `name = \"repetition\"` below `[project]`";
            self.add(header, "The project has no `name`", hint);
        }
        Some((name?, version))
    }

    /// Whether a later version will use this key. It would do nothing today.
    fn is_planned(&mut self, key: &str, span: toml_span::Span) -> bool {
        let (what, hint) = match key {
            "main" => (
                "`main`",
                "Remove it, and name the program: `qclang compile src/main.qc`. It will come with `qclang build`",
            ),
            "dependencies" => (
                "`[dependencies]`",
                "Remove it. Programs can import `std` and the files of their own project. It will come with `qclang build` and `qclang fetch`",
            ),
            _ => return false,
        };
        self.add(span, format!("{what} is not supported yet"), hint);
        true
    }

    /// The text of a key, if it is there.
    fn string<'v>(&mut self, table: &'v Table, key: &str) -> Option<(&'v str, toml_span::Span)> {
        let value = table.get(key)?;
        let text = value.as_str();
        if text.is_none() {
            self.add(
                value.span,
                format!("`{key}` has to be text in quotes, not {}", kind(value)),
                format!("Write `{key} = \"{}\"`", example(key)?),
            );
        }
        Some((text?, value.span))
    }

    fn name(&mut self, table: &Table) -> Option<String> {
        let (name, span) = self.string(table, "name")?;
        let hint = "Use letters from a to z, digits, `-` and `_`, and start with a letter";
        let right = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if name.is_empty() {
            self.add(span, "The name of the project is empty", hint);
        } else if !name.starts_with(|c: char| c.is_ascii_alphabetic()) || !name.chars().all(right) {
            self.add(span, "This cannot be the name of a project", hint);
        } else if name == "std" {
            self.add(
                span,
                "A project cannot be called `std`, which is the library of the compiler",
                "Give it another name",
            );
        }
        Some(name.to_string())
    }

    fn version(&mut self, table: &Table) -> Option<String> {
        let (version, span) = self.string(table, "version")?;
        let number = |part: &str| {
            let digits = !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
            digits && (part == "0" || !part.starts_with('0'))
        };
        let parts: Vec<&str> = version.split('.').collect();
        if parts.len() != 3 || !parts.into_iter().all(number) {
            self.add(
                span,
                "This is not a version of a project",
                "Write three numbers without zeros in front of them, as in `0.1.0`",
            );
        }
        Some(version.to_string())
    }
}

/// What a value is, after "not".
fn kind(value: &Value) -> &'static str {
    match value.as_ref() {
        ValueInner::String(_) => "text",
        ValueInner::Integer(_) | ValueInner::Float(_) => "a number",
        ValueInner::Boolean(_) => "`true` or `false`",
        ValueInner::Array(_) => "a list",
        ValueInner::Table(_) => "a table",
    }
}
