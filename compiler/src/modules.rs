//! The files of a program: `import std::states;` and `import "lib/adders.qc";`.
//!
//! [`load`] reads the program and everything that it imports, each file once, and
//! [`Graph::check_names`] looks up the functions that are called with a module in front. Each file
//! is then checked on its own, with the names that it uses itself. For the circuit,
//! [`Graph::link`] joins all files into one program, where every function has a name of its own.
//!
//! The rules for paths are the same on every system:
//!
//! * A path is relative to the file with the import, and has `/` between its parts.
//! * It has to be spelled like the file on disk, also in upper and lower case.
//! * It never leaves the **root folder**: not with `..`, not with a link, and not as an absolute
//!   path. This is the folder of the program, or that of the `qclang.toml` that it belongs to.

use crate::ast::{Expect, Expr, Function, Import, ModulePath, Program, Span, Stmt, Type};
use crate::diagnostic::{closest, some_of, Diagnostic, Phase, SourceFile, Sources};
use crate::lexer::{is_gate_name, is_keyword};
use crate::semantics::TypeRegistry;
use std::collections::HashMap;

/// The library that comes with the compiler. It is part of the program, so that it works offline
/// and in a browser. A test compares the list with the folder.
pub const STD: &[(&str, &str)] = &[
    ("gates", include_str!("../../std/gates.qc")),
    ("states", include_str!("../../std/states.qc")),
];

/// How many files can import each other in a row, as for code inside code. Without a limit, a very
/// long row would end the compiler with a stack overflow.
const MAX_DEPTH: usize = 200;

/// Where the text of an imported file comes from. Paths are relative to the root folder, with `/`
/// between their parts and without `.` or `..`.
pub trait Files {
    /// The real path of a file. Two paths to the same file have the same one.
    fn find(&self, path: &str) -> Result<String, Missing>;

    /// The text of a file, by its real path.
    fn read(&self, path: &str) -> Result<String, Missing>;

    /// How messages show a file.
    fn show(&self, path: &str) -> String {
        path.to_string()
    }

    /// The full path of `qclang.toml` if its folder is the root folder. Otherwise, the root folder
    /// is that of the program.
    fn project(&self) -> Option<&str> {
        None
    }
}

/// Why an imported file cannot be used.
#[derive(Debug, Clone, PartialEq)]
pub enum Missing {
    /// `similar` is a path that exists.
    NotFound {
        similar: Option<String>,
    },
    /// It exists, but with other upper and lower case letters.
    Spelled(String),
    /// A link leads out of the root folder.
    Outside,
    Folder,
    NotText,
    Unreadable(String),
    /// There are no other files. The text says where, for the start of the message.
    NoFiles(&'static str),
}

/// For a program that is only a text, such as "The playground". `std` works all the same.
pub struct NoFiles(pub &'static str);

impl Files for NoFiles {
    fn find(&self, _: &str) -> Result<String, Missing> {
        Err(Missing::NoFiles(self.0))
    }

    fn read(&self, _: &str) -> Result<String, Missing> {
        Err(Missing::NoFiles(self.0))
    }
}

/// The file where the compiler starts.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    /// As messages show it.
    pub name: &'a str,
    /// From the root folder. Imports are relative to it.
    pub path: &'a str,
    /// Its real path, as from [`Files::find`].
    pub real_path: &'a str,
    pub text: &'a str,
}

impl<'a> Start<'a> {
    /// A program that is only a text.
    pub fn text(name: &'a str, text: &'a str) -> Self {
        Self {
            name,
            path: name,
            real_path: name,
            text,
        }
    }
}

/// One file of a program.
#[derive(Debug, Clone)]
pub struct Module {
    /// From the root folder, or `std::states`.
    pub path: String,
    /// Part of `std`.
    pub library: bool,
    pub program: Program,
    pub uses: Vec<Use>,
}

/// An import that has been found.
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    /// How the file calls the module.
    pub name: String,
    /// The number of the module.
    pub module: usize,
    /// The path in the import.
    pub span: Span,
}

/// A program and all files that it imports, directly or through others.
#[derive(Debug, Clone)]
pub struct Graph {
    /// Numbered as in [`Span::file`]. The program itself is number 0.
    pub modules: Vec<Module>,
    /// Each file after those that it imports.
    pub order: Vec<usize>,
}

/// Read a program and everything that it imports.
///
/// The [`Sources`] are for showing errors, so they are always there.
pub fn load(start: Start, files: &dyn Files) -> (Sources, Result<Graph, Vec<Diagnostic>>) {
    let mut loader = Loader {
        files,
        sources: Sources::single(start.name, start.text),
        modules: Vec::new(),
        known: HashMap::from([((false, start.real_path.to_string()), 0)]),
        chain: Vec::new(),
        order: Vec::new(),
        errors: Vec::new(),
    };
    loader.visit(start.path.to_string(), false, start.text);
    let Loader {
        sources,
        modules,
        order,
        errors,
        ..
    } = loader;
    match errors.is_empty() {
        true => (sources, Ok(Graph { modules, order })),
        false => (sources, Err(errors)),
    }
}

struct Loader<'a> {
    files: &'a dyn Files,
    sources: Sources,
    modules: Vec<Module>,
    /// The number of each file: whether it is part of `std`, and its real path or `std::states`.
    known: HashMap<(bool, String), usize>,
    /// The files whose imports are being followed, each imported by the one before.
    chain: Vec<usize>,
    order: Vec<usize>,
    errors: Vec<Diagnostic>,
}

impl Loader<'_> {
    /// Read a new file and what it imports.
    fn visit(&mut self, path: String, library: bool, text: &str) {
        let number = self.modules.len();
        let program = match crate::Compiler::parse_file(text, number) {
            Ok(program) => Some(program),
            Err(errors) => {
                self.errors.extend(errors);
                None
            }
        };
        let imports = program.as_ref().map(|p| p.imports.clone());
        self.modules.push(Module {
            path,
            library,
            program: program.unwrap_or_default(),
            uses: Vec::new(),
        });
        self.chain.push(number);
        for import in imports.iter().flatten() {
            match self.follow(number, import) {
                Ok(found) => self.modules[number].uses.push(found),
                Err(error) => self.errors.push(*error),
            }
        }
        self.chain.pop();
        self.order.push(number);
    }

    /// Find the module of an import, and read it if it is new.
    fn follow(&mut self, from: usize, import: &Import) -> Found<Use> {
        let wrong = |message: String, hint: String| problem(&import.span, message, hint);
        if import.late {
            return Err(wrong(
                "Imports have to stand at the top of the file".into(),
                "Move this line above the first `fn`, `struct` or `type`".into(),
            ));
        }
        let (stem, path, library) = match &import.module {
            ModulePath::Std(name) => {
                let path = format!("std::{name}");
                let Some(text) = library_text(&path) else {
                    return Err(no_library_module(name, &import.span));
                };
                (name.clone(), path, Some(text))
            }
            ModulePath::File(path) => (
                file_stem(path).to_string(),
                self.find(from, path)
                    .map_err(|(message, hint)| wrong(message, hint))?,
                None,
            ),
        };
        let key = (library.is_some(), path.clone());

        let name = import.alias.clone().unwrap_or_else(|| stem.clone());
        let written = match &import.module {
            ModulePath::Std(name) => format!("std::{name}"),
            ModulePath::File(path) => format!("\"{path}\""),
        };
        if name == "std" {
            return Err(wrong(
                "A module cannot be called 'std', which is the library of the compiler".into(),
                format!("Give it another name: `import {written} as ...;`"),
            ));
        }
        if !is_name(&name) {
            return Err(wrong(
                format!("'{name}' cannot be the name of a module"),
                format!(
                    "Give it a name that can stand in front of `::`, as in `import {written} as {};`",
                    as_name(&name)
                ),
            ));
        }

        // The same file, or another one with the same name?
        let known = self.known.get(&key).copied();
        let mut uses = self.modules[from].uses.iter();
        if let Some(first) = uses.find(|used| used.name == name) {
            let (message, hint) = if known == Some(first.module) {
                (
                    format!("'{name}' is imported twice"),
                    "Remove one of the two imports".to_string(),
                )
            } else {
                (
                    format!("Two modules are called '{name}'"),
                    format!("Give one of them another name: `import {written} as ...;`"),
                )
            };
            let error = wrong(message, hint);
            return Err(Box::new(error.relate(&first.span, "first import", "")));
        }
        let found = |module| Use {
            name: name.clone(),
            module,
            span: import.span.clone(),
        };

        if let Some(number) = known {
            if let Some(start) = self.chain.iter().position(|n| *n == number) {
                return Err(self.cycle(start, &import.span));
            }
            return Ok(found(number));
        }
        if self.chain.len() > MAX_DEPTH {
            return Err(wrong(
                format!("More than {MAX_DEPTH} files import each other in a row"),
                "Put some of them into one file, or import them from the program".into(),
            ));
        }
        let (shown, text) = match library {
            Some(text) => (format!("std/{stem}.qc"), text.to_string()),
            None => {
                let text = self.files.read(&path).map_err(|missing| {
                    let (message, hint) = self.explain(from, &path, &path, missing);
                    wrong(message, hint)
                })?;
                (self.files.show(&path), text)
            }
        };
        let number = self.sources.add(SourceFile {
            name: shown,
            text: text.clone(),
            imported: Some(import.span.clone()),
            manifest: false,
        });
        self.known.insert(key, number);
        self.visit(path, library.is_some(), &text);

        let functions = &self.modules[number].program.functions;
        if let Some(main) = functions.iter().find(|f| f.name == "main") {
            let error = wrong(
                format!("`{}` has a `main` function", self.modules[number].path),
                "Only the program itself has a `main`. Move it into a file of its own".into(),
            );
            return Err(Box::new(error.relate(&main.span, "this one", "")));
        }
        Ok(found(number))
    }

    /// The real path of the file that an import names.
    fn find(&self, from: usize, path: &str) -> Result<String, (String, String)> {
        let module = &self.modules[from];
        if module.library {
            let hint = "The library is part of the compiler and has no other files";
            return Err((
                "A module of `std` can only import `std`".into(),
                hint.into(),
            ));
        }
        let full = resolve(&module.path, path, || self.outside(path, "is outside"))?;
        self.files
            .find(&full)
            .map_err(|missing| self.explain(from, path, &full, missing))
    }

    /// The message and the hint for a file that cannot be used. `full` is the path from the root.
    fn explain(&self, from: usize, path: &str, full: &str, missing: Missing) -> (String, String) {
        let from = self.modules[from].path.as_str();
        match missing {
            Missing::NotFound { similar } => {
                let hint = if let Some(similar) = similar {
                    format!("Did you mean `{}`?", relative(from, &similar))
                } else if library_text(&format!("std::{}", file_stem(full))).is_some() {
                    format!("For the library, write `import std::{};`", file_stem(full))
                } else {
                    "Check the spelling and the folder".to_string()
                };
                (
                    format!("Cannot find `{path}`"),
                    format!("The path is relative to `{from}`. {hint}"),
                )
            }
            Missing::Spelled(right) => (
                format!("`{path}` is spelled `{}` on disk", relative(from, &right)),
                "Write it in the same way: on some systems, upper and lower case are different files"
                    .to_string(),
            ),
            Missing::Outside => self.outside(path, "is a link that leads out of"),
            Missing::Folder => (
                format!("`{path}` is a folder, not a file"),
                "Name one of the files in it".to_string(),
            ),
            Missing::NotText => (
                format!("`{path}` is not UTF-8 text"),
                "Save the file as UTF-8".to_string(),
            ),
            Missing::Unreadable(reason) => (
                format!("Cannot read `{path}`: {reason}"),
                "Check whether other programs can open the file".to_string(),
            ),
            Missing::NoFiles(place) => (
                format!("{place} has only one file"),
                "Copy the functions into this program. `import std::...` works".to_string(),
            ),
        }
    }

    fn outside(&self, path: &str, how: &str) -> (String, String) {
        let main = &self.modules[0].path;
        match self.files.project() {
            Some(file) => (
                format!("`{path}` {how} the folder of the project"),
                format!("Move the file into the folder of `{file}`"),
            ),
            None => (
                format!("`{path}` {how} the folder of the program"),
                format!("Move the file into the folder of `{main}`, compile a program in a folder above both, or write a `qclang.toml` in that folder"),
            ),
        }
    }

    fn cycle(&self, start: usize, span: &Span) -> Box<Diagnostic> {
        let path = |number: &usize| format!("`{}`", self.modules[*number].path);
        let mut way: Vec<String> = self.chain[start..].iter().map(path).collect();
        if way.len() == 1 {
            return problem(
                span,
                format!("{} imports itself", way[0]),
                "Remove this line. A file can use its own functions without an import",
            );
        }
        way.push(way[0].clone());
        problem(
            span,
            format!("{} imports itself: {}", way[0], way.join(" -> ")),
            "Move the functions that both need into a third file",
        )
    }
}

type Found<T> = Result<T, Box<Diagnostic>>;

fn problem(span: &Span, message: impl Into<String>, hint: impl Into<String>) -> Box<Diagnostic> {
    Box::new(Diagnostic::error(Phase::Import, span, message, hint))
}

/// The text of `std::states`.
fn library_text(key: &str) -> Option<&'static str> {
    let name = key.strip_prefix("std::")?;
    let found = STD.iter().find(|(module, _)| *module == name);
    found.map(|(_, text)| *text)
}

fn no_library_module(name: &str, span: &Span) -> Box<Diagnostic> {
    let names: Vec<&str> = STD.iter().map(|(name, _)| *name).collect();
    let hint = match closest(name, names.iter().copied()) {
        Some(similar) => format!("Did you mean '{similar}'?"),
        None => format!("It has: {}", some_of(&names)),
    };
    problem(span, format!("`std` has no module '{name}'"), hint)
}

// ------------------------------------------------------------------------ paths

/// The path from the root folder of a file that `from` imports as `path`. `outside` is the error for
/// a path that leaves that folder.
///
/// The rules do not depend on the system, so that a program works everywhere or nowhere.
fn resolve(
    from: &str,
    path: &str,
    outside: impl Fn() -> (String, String),
) -> Result<String, (String, String)> {
    let wrong = |message: String, hint: String| Err((message, hint));
    if path.is_empty() {
        return wrong(
            "The path is empty".into(),
            "Name a file, as in `import \"adders.qc\";`".into(),
        );
    }
    let mut start = path.chars();
    let drive = start.next().is_some_and(|c| c.is_ascii_alphabetic()) && start.next() == Some(':');
    if path.starts_with(['/', '\\']) || drive || path.contains("://") {
        return wrong(
            "Cannot import an absolute path".into(),
            "Use a path relative to this file, so that the program works on other computers".into(),
        );
    }
    if path.contains('\\') {
        return wrong(
            "Write `/` between folders, not `\\`".into(),
            format!(
                "`import \"{}\";` works on every system",
                path.replace('\\', "/")
            ),
        );
    }
    let forbidden = |c: &char| c.is_control() || ":<>|?*".contains(*c);
    if let Some(c) = path.chars().find(forbidden) {
        let what = if c.is_control() {
            "An invisible character".to_string()
        } else {
            format!("`{c}`")
        };
        return wrong(
            format!("{what} cannot be part of a file name on every system"),
            "Rename the file. Letters, digits, `_` and `-` work everywhere".into(),
        );
    }
    if path.split('/').any(str::is_empty) {
        return wrong(
            format!("`{path}` has an empty part"),
            "Write one `/` between folders, and the name of the file at the end".into(),
        );
    }
    let Some(stem) = path.strip_suffix(".qc") else {
        let last = path.rsplit('/').next().unwrap_or(path);
        return wrong(
            format!("`{path}` does not end in `.qc`"),
            match last.contains('.') {
                true => "Only QCLang files can be imported".into(),
                false => format!("Write `import \"{path}.qc\";`"),
            },
        );
    };
    if stem.is_empty() || stem.ends_with('/') {
        return wrong(
            format!("`{path}` has no name in front of `.qc`"),
            "Name a file, as in `import \"adders.qc\";`".into(),
        );
    }

    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(outside());
                }
            }
            part => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}

/// How `from` has to write the path of `to`. Both are relative to the root folder.
fn relative(from: &str, to: &str) -> String {
    let mut from: Vec<&str> = from.split('/').collect();
    from.pop();
    let to: Vec<&str> = to.split('/').collect();
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = from[same..].iter().map(|_| "..");
    let parts: Vec<&str> = up.chain(to[same..].iter().copied()).collect();
    parts.join("/")
}

/// `adders` for `lib/adders.qc`.
fn file_stem(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".qc").unwrap_or(name)
}

fn is_name(name: &str) -> bool {
    let first = name.chars().next();
    first.is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !is_keyword(name)
}

/// The nearest valid name, for a hint.
fn as_name(name: &str) -> String {
    let letter = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let name: String = name.chars().map(letter).collect();
    match is_name(&name) {
        true => name,
        false => format!("m_{name}"),
    }
}

// ------------------------------------------------------------------------ names

/// The name of a function or type inside a [`Program`].
enum Name<'a> {
    Function(&'a mut String, &'a Span),
    Type(&'a mut String),
}

type Visit<'a> = &'a mut dyn FnMut(Name);

impl Graph {
    /// Every function with a module in front has to exist and be `pub`.
    pub fn check_names(&self) -> Vec<Diagnostic> {
        let mut errors = Vec::new();
        for number in &self.order {
            for function in &self.modules[*number].program.functions {
                in_function(&mut function.clone(), &mut |name| {
                    if let Name::Function(name, span) = name {
                        if name.contains("::") {
                            errors.extend(self.find(*number, name, span).err().map(|e| *e));
                        }
                    }
                });
            }
        }
        errors
    }

    /// The function that `name` stands for in a file: `states::ghz3`.
    fn find(&self, file: usize, name: &str, span: &Span) -> Found<(usize, &Function)> {
        let parts: Vec<&str> = name.split("::").collect();
        // Only the name, without the arguments of the call.
        let tokens = 2 * parts.len() - 1;
        let span = &Span {
            end: span.start + tokens,
            ..span.clone()
        };
        let uses = &self.modules[file].uses;
        let [module, function] = parts[..] else {
            return Err(self.too_long(uses, name, &parts, span));
        };
        if module == "std" {
            let has = |text: &str| text.contains(&format!("pub fn {function}("));
            let known = STD.iter().find(|(_, text)| has(text));
            return Err(problem(
                span,
                "`std` is a library of modules, and has no functions itself",
                match known {
                    Some((module, _)) => self.short_form(uses, module, function),
                    None => "Name one of its modules, as in `states::ghz3(q)`".to_string(),
                },
            ));
        }
        let Some(used) = uses.iter().find(|used| used.name == module) else {
            let names = uses.iter().map(|used| used.name.as_str());
            // Perhaps only another file has the import.
            let other = |m: &&Module| !m.library && file_stem(&m.path) == module;
            let hint = if library_text(&format!("std::{module}")).is_some() {
                format!("Add `import std::{module};` at the top")
            } else if let Some(other) = self.modules.iter().skip(1).find(other) {
                let path = relative(&self.modules[file].path, &other.path);
                format!("Add `import \"{path}\";` at the top")
            } else if let Some(similar) = closest(module, names) {
                format!("Did you mean '{similar}'?")
            } else {
                format!("Add `import \"{module}.qc\";` at the top")
            };
            return Err(problem(
                span,
                format!("Module '{module}' is not imported"),
                hint,
            ));
        };
        let target = &self.modules[used.module];
        let functions = &target.program.functions;
        let Some(found) = functions.iter().find(|f| f.name == function) else {
            let public = functions.iter().filter(|f| f.public);
            let names: Vec<&str> = public.map(|f| f.name.as_str()).collect();
            let hint = if let Some(similar) = closest(function, names.iter().copied()) {
                format!("Did you mean '{similar}'?")
            } else if is_gate_name(function) {
                format!(
                    "Gates belong to no module: write `{}(...)`",
                    function.to_uppercase()
                )
            } else if names.is_empty() {
                format!("`{}` has no `pub fn`", target.path)
            } else {
                format!("It has: {}", some_of(&names))
            };
            return Err(problem(
                span,
                format!("Module '{module}' has no function '{function}'"),
                hint,
            ));
        };
        if !found.public {
            let hint = match target.library {
                true => "It only helps the other functions of the library".to_string(),
                false => {
                    format!("Write `pub fn {function}` there, so that other files can call it")
                }
            };
            let message = format!("'{function}' is private to `{}`", target.path);
            let error = problem(span, message, hint);
            return Err(Box::new(error.relate(&found.span, "without `pub`", "")));
        }
        if let Some(def) = struct_in(found, &target.program) {
            return Err(problem(
                span,
                format!(
                    "'{function}' uses the `struct` '{def}' of `{}`, so other files cannot call it",
                    target.path
                ),
                "A `struct` can only be used in its own file. Pass its fields one by one",
            ));
        }
        Ok((used.module, found))
    }

    /// `std::states::ghz3(q)` or `a::b::c(q)`.
    fn too_long(&self, uses: &[Use], name: &str, parts: &[&str], span: &Span) -> Box<Diagnostic> {
        if let ["std", module, _] = parts {
            if library_text(&format!("std::{module}")).is_none() {
                return no_library_module(module, span);
            }
        }
        let hint = match parts {
            ["std", module, function] => self.short_form(uses, module, function),
            [.., module, function] => {
                format!("Import '{module}' in this file, and write `{module}::{function}(...)`")
            }
            _ => String::new(),
        };
        let message =
            format!("`{name}` is too long: only the module and the function belong in a call");
        problem(span, message, hint)
    }

    /// How a file has to call a function of `std`.
    fn short_form(&self, uses: &[Use], module: &str, function: &str) -> String {
        let path = format!("std::{module}");
        let mut uses = uses.iter();
        match uses.find(|used| self.modules[used.module].path == path) {
            Some(Use { name, .. }) => format!("Write `{name}::{function}(...)`"),
            None => format!(
                "Add `import std::{module};` at the top, and write `{module}::{function}(...)`"
            ),
        }
    }

    /// The functions of other files that a file can call, by the names that it uses for them. Their
    /// types are resolved, because the names of types belong to the other file.
    ///
    /// `types` knows the types of each file, by its number.
    pub fn externals(&self, file: usize, types: &[Option<TypeRegistry>]) -> Vec<Function> {
        let mut externals = Vec::new();
        for used in &self.modules[file].uses {
            let Some(types) = &types[used.module] else {
                continue;
            };
            let program = &self.modules[used.module].program;
            let resolve = |ty: &Type| types.resolve_type(ty).unwrap_or_else(|_| ty.clone());
            for function in program.functions.iter().filter(|f| f.public) {
                // `check_names` has refused every call of these.
                if struct_in(function, program).is_some() {
                    continue;
                }
                let mut params = function.params.clone();
                for param in &mut params {
                    param.ty = resolve(&param.ty);
                }
                externals.push(Function {
                    name: format!("{}::{}", used.name, function.name),
                    params,
                    return_type: resolve(&function.return_type),
                    ..function.clone()
                });
            }
        }
        externals
    }

    /// All files as one program. Functions and types of the program itself keep their names.
    pub fn link(&self) -> Program {
        let mut all = Program::default();
        for number in &self.order {
            let module = &self.modules[*number];
            let mut program = module.program.clone();
            if self.modules.len() > 1 {
                self.make_unique(*number, &mut program);
            }
            all.functions.append(&mut program.functions);
            all.type_aliases.append(&mut program.type_aliases);
            all.struct_defs.append(&mut program.struct_defs);
        }
        all.source.clone_from(&self.modules[0].program.source);
        all
    }

    fn make_unique(&self, number: usize, program: &mut Program) {
        let types = TypeRegistry::of(program);
        let mut rename = |name: Name| match name {
            Name::Function(name, span) => {
                let target = match name.contains("::") {
                    true => self.find(number, name, span).ok(),
                    false => None,
                };
                *name = match target {
                    Some((other, function)) => unique(&function.name, other),
                    None => unique(name, number),
                };
            }
            Name::Type(name) => {
                if !types.builtin_types.contains_key(name)
                    && (types.type_aliases.contains_key(name)
                        || types.struct_defs.contains_key(name))
                {
                    *name = unique(name, number);
                }
            }
        };
        for function in &mut program.functions {
            in_function(function, &mut rename);
            function.name = unique(&function.name, number);
        }
        for alias in &mut program.type_aliases {
            in_type(&mut alias.target, &mut rename);
            rename(Name::Type(&mut alias.name));
        }
        for def in &mut program.struct_defs {
            for field in &mut def.fields {
                in_type(&mut field.ty, &mut rename);
            }
            rename(Name::Type(&mut def.name));
        }
    }

    /// Put the names of the source back into a problem that was found after [`Graph::link`].
    pub fn restore_names(&self, mut diagnostic: Diagnostic) -> Diagnostic {
        if self.modules.len() == 1 {
            return diagnostic;
        }
        let file = diagnostic.span.as_ref().map_or(0, |span| span.file);
        let texts = [&mut diagnostic.message, &mut diagnostic.detail];
        for text in texts.into_iter().chain(&mut diagnostic.hint) {
            *text = self.restore(text, file);
        }
        for (_, text) in &mut diagnostic.notes {
            *text = self.restore(text, file);
        }
        for (span, label) in &mut diagnostic.related {
            *label = self.restore(label, span.file);
        }
        diagnostic
    }

    /// Write every unique name in `text` as `file` would.
    pub fn restore(&self, text: &str, file: usize) -> String {
        let mut out = String::with_capacity(text.len());
        let mut parts = text.split(MARK);
        out += parts.next().unwrap_or("");
        while let (Some(number), Some(rest)) = (parts.next(), parts.next()) {
            let owner: usize = number.parse().unwrap_or(file);
            if owner != file {
                let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
                let start = out.trim_end_matches(word).len();
                let mut uses = self.modules[file].uses.iter();
                let used = uses.find(|used| used.module == owner);
                let path = &self.modules[owner].path;
                let module = used.map_or_else(
                    || file_stem(path).rsplit("::").next().unwrap_or(path),
                    |used| used.name.as_str(),
                );
                out.insert_str(start, &format!("{module}::"));
            }
            out += rest;
        }
        out
    }
}

/// Stands around the number of the file in a unique name. No program can write such a name.
const MARK: char = '\u{1f}';

fn unique(name: &str, file: usize) -> String {
    match file {
        0 => name.to_string(),
        file => format!("{name}{MARK}{file}{MARK}"),
    }
}

/// The first `struct` in the signature of a function.
fn struct_in(function: &Function, program: &Program) -> Option<String> {
    fn find(ty: &Type, program: &Program, depth: usize) -> Option<String> {
        match ty {
            Type::Named(name) => {
                if program.struct_defs.iter().any(|def| def.name == *name) {
                    return Some(name.clone());
                }
                let mut aliases = program.type_aliases.iter();
                let alias = aliases.find(|alias| alias.name == *name)?;
                // An alias of itself is an error of its own file.
                (depth > 0).then(|| find(&alias.target, program, depth - 1))?
            }
            Type::Array(inner, _) => find(inner, program, depth),
            Type::Tuple(types) => types.iter().find_map(|ty| find(ty, program, depth)),
            _ => None,
        }
    }
    let types = function.params.iter().map(|param| &param.ty);
    let mut types = types.chain([&function.return_type]);
    types.find_map(|ty| find(ty, program, program.type_aliases.len()))
}

fn in_function(function: &mut Function, visit: Visit) {
    for param in &mut function.params {
        in_type(&mut param.ty, visit);
    }
    in_type(&mut function.return_type, visit);
    for promise in &mut function.promises {
        if let Expect::SameAs(name, span) = &mut promise.expect {
            visit(Name::Function(name, span));
        }
    }
    for stmt in &mut function.body {
        in_stmt(stmt, visit);
    }
}

fn in_type(ty: &mut Type, visit: Visit) {
    match ty {
        Type::Named(name) => visit(Name::Type(name)),
        Type::Array(inner, _) => in_type(inner, visit),
        Type::Tuple(types) => types.iter_mut().for_each(|ty| in_type(ty, visit)),
        Type::Function(params, result) => {
            params.iter_mut().for_each(|ty| in_type(ty, visit));
            in_type(result, visit);
        }
        Type::Int
        | Type::Float
        | Type::Bool
        | Type::String
        | Type::Qubit
        | Type::Qreg(_)
        | Type::Cbit
        | Type::Unit => {}
    }
}

fn in_stmt(stmt: &mut Stmt, visit: Visit) {
    match stmt {
        Stmt::Let(_, ty, value, _, _) => {
            in_type(ty, visit);
            in_expr(value, visit);
        }
        Stmt::Expr(expr, _) | Stmt::Assign(_, expr, _) | Stmt::Return(Some(expr), _) => {
            in_expr(expr, visit)
        }
        Stmt::Block(stmts, _) => stmts.iter_mut().for_each(|stmt| in_stmt(stmt, visit)),
        Stmt::If(condition, then, other, _) => {
            in_expr(condition, visit);
            in_stmt(then, visit);
            other.iter_mut().for_each(|stmt| in_stmt(stmt, visit));
        }
        Stmt::QIf(condition, then, other, _) => {
            in_expr(condition, visit);
            in_stmt(then, visit);
            other.iter_mut().for_each(|stmt| in_stmt(stmt, visit));
        }
        Stmt::While(condition, body, _) => {
            in_expr(condition, visit);
            in_stmt(body, visit);
        }
        Stmt::ForRange(_, start, end, step, body, _)
        | Stmt::QForRange(_, start, end, step, body, _) => {
            in_expr(start, visit);
            in_expr(end, visit);
            step.iter_mut().for_each(|step| in_expr(step, visit));
            in_stmt(body, visit);
        }
        Stmt::TypeAlias(alias, _) => in_type(&mut alias.target, visit),
        Stmt::StructDef(def, _) => {
            let fields = def.fields.iter_mut();
            fields.for_each(|field| in_type(&mut field.ty, visit));
        }
        Stmt::Return(None, _) | Stmt::Break(_) | Stmt::Continue(_) => {}
    }
}

fn in_expr(expr: &mut Expr, visit: Visit) {
    match expr {
        Expr::Call(name, args, span) => {
            visit(Name::Function(name, span));
            args.iter_mut().for_each(|arg| in_expr(arg, visit));
        }
        Expr::StructLiteral(name, fields, _) => {
            visit(Name::Type(name));
            let fields = fields.iter_mut();
            fields.for_each(|(_, value)| in_expr(value, visit));
        }
        Expr::GateApply(gate, args, _) => {
            let angles = gate.angles_mut().into_iter();
            angles.for_each(|angle| in_expr(angle, visit));
            args.iter_mut().for_each(|arg| in_expr(arg, visit));
        }
        Expr::Tuple(values, _) => values.iter_mut().for_each(|value| in_expr(value, visit)),
        Expr::BinaryOp(left, _, right, _) | Expr::Index(left, right, _) => {
            in_expr(left, visit);
            in_expr(right, visit);
        }
        Expr::UnaryOp(_, inner, _) | Expr::MemberAccess(inner, _, _) | Expr::Measure(inner, _) => {
            in_expr(inner, visit)
        }
        Expr::LiteralInt(..)
        | Expr::LiteralFloat(..)
        | Expr::LiteralBool(..)
        | Expr::LiteralString(..)
        | Expr::LiteralQubit(..)
        | Expr::Variable(..) => {}
    }
}
