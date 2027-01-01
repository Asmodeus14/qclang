//! Programs with several files: `import`, `pub fn` and `std`.
//!
//! Most tests keep their files in memory. Those about paths and links use real ones.
use qclang_compiler::disk::Folder;
use qclang_compiler::modules::{Files, Missing, Start};
use qclang_compiler::{Build, CompilationResult, Compiler};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Files in memory, by their path from the root folder.
struct Memory(BTreeMap<String, String>);

impl Files for Memory {
    fn find(&self, path: &str) -> Result<String, Missing> {
        match self.0.contains_key(path) {
            true => Ok(path.to_string()),
            false => Err(Missing::NotFound { similar: None }),
        }
    }

    fn read(&self, path: &str) -> Result<String, Missing> {
        Ok(self.0[path].clone())
    }
}

/// The first file is the program. Compile it without `-O`; it may have no `main`.
fn build(files: &[(&str, &str)]) -> Build {
    let (path, text) = files[0];
    let files = files.iter().map(|(p, t)| (p.to_string(), t.to_string()));
    let files = Memory(files.collect());
    let build = Compiler::build_files(Start::text(path, text), &files, false, false);
    // The names that the compiler uses inside must never be seen.
    let mut seen: Vec<String> = build.reports.iter().map(|r| r.function.clone()).collect();
    seen.extend(build.warnings.iter().map(|w| build.sources.render_plain(w)));
    match &build.result {
        Ok(Some(done)) => seen.extend([done.qasm.clone(), done.ir.to_text()]),
        Ok(None) => {}
        Err(errors) => seen.extend(errors.iter().map(|e| build.sources.render_plain(e))),
    }
    for text in seen {
        assert!(!text.contains('\u{1f}'), "{text:?}");
    }
    build
}

fn ok(files: &[(&str, &str)]) -> CompilationResult {
    let build = build(files);
    match build.result {
        Ok(result) => result.expect("a `main`"),
        Err(_) => panic!("{}", errors(&build)),
    }
}

/// All errors as the command line shows them.
fn errors(build: &Build) -> String {
    let errors = build.result.as_ref().expect_err("an error");
    let errors: Vec<_> = errors
        .iter()
        .map(|e| build.sources.render_plain(e))
        .collect();
    errors.join("\n")
}

/// The complete text of the errors.
fn shows(files: &[(&str, &str)], expected: &str) {
    let shown = errors(&build(files));
    assert_eq!(shown, expected.trim_start_matches('\n'), "\n{shown}");
}

const MAIN: &str = "fn main() -> int { return 0; }\n";
const ADDERS: &str = "pub fn half(inout a: qubit, inout b: qubit, inout carry: qubit) {
    CCX(a, b, carry);
    CNOT(a, b);
}
fn carry(inout a: qubit) { X(a); }
";

/// A program that imports something and does something with `q` and `r`.
fn program(imports: &str, body: &str) -> String {
    format!(
        "{imports}
fn main() -> int {{
    qreg q[3] = |000>;
    qubit r = |0>;
    {body}
    return 0;
}}
"
    )
}

// ------------------------------------------------------- one text for every mistake

#[test]
fn a_missing_file() {
    shows(
        &[("main.qc", &format!("import \"lib/adder.qc\";\n{MAIN}"))],
        "
error[import]: cannot find `lib/adder.qc`
 --> main.qc:1:8
  |
1 | import \"lib/adder.qc\";
  |        ^^^^^^^^^^^^^^
  |
  = hint: the path is relative to `main.qc`. Check the spelling and the folder
",
    );
    shows(
        &[
            ("main.qc", &format!("import \"lib/a.qc\";\n{MAIN}")),
            ("lib/a.qc", "import \"states.qc\";\n"),
        ],
        "
error[import]: cannot find `states.qc`
 --> lib/a.qc:1:8
  |
1 | import \"states.qc\";
  |        ^^^^^^^^^^^
  |
  = note: imported at main.qc:1:8
  = hint: the path is relative to `lib/a.qc`. For the library, write `import std::states;`
",
    );
}

#[test]
fn a_missing_module_of_the_library() {
    shows(
        &[("main.qc", &format!("import std::state;\n{MAIN}"))],
        "
error[import]: `std` has no module 'state'
 --> main.qc:1:8
  |
1 | import std::state;
  |        ^^^^^^^^^^
  |
  = hint: did you mean 'states'?
",
    );
    let far = build(&[("main.qc", &format!("import std::chemistry;\n{MAIN}"))]);
    assert!(errors(&far).contains("= hint: it has: gates, states\n"));
}

#[test]
fn a_missing_function() {
    shows(
        &[(
            "main.qc",
            &program("import std::states;", "states::ghz(q);"),
        )],
        "
error[import]: module 'states' has no function 'ghz'
 --> main.qc:5:5
  |
5 |     states::ghz(q);
  |     ^^^^^^^^^^^
  |
  = hint: did you mean 'ghz3'?
",
    );
    for (import, call, hint) in [
        ("import std::states;", "states::w(q)", "it has: ghz3"),
        (
            "import std::gates;",
            "gates::h(r)",
            "gates belong to no module: write `H(...)`",
        ),
        ("import \"no.qc\";", "no::f(r)", "`no.qc` has no `pub fn`"),
    ] {
        let main = program(import, &format!("{call};"));
        let build = build(&[("main.qc", &main), ("no.qc", "fn g() -> int { return 1; }")]);
        let shown = errors(&build);
        assert!(shown.ends_with(&format!("= hint: {hint}\n")), "{shown}");
    }
}

#[test]
fn a_module_that_is_not_imported() {
    shows(
        &[("main.qc", &program("", "states::ghz3(q);"))],
        "
error[import]: module 'states' is not imported
 --> main.qc:5:5
  |
5 |     states::ghz3(q);
  |     ^^^^^^^^^^^^
  |
  = hint: add `import std::states;` at the top
",
    );
    // Nothing leaks out of a module, also not what it imports itself.
    shows(
        &[
            ("main.qc", &program("import \"lib/a.qc\";", "b::flip(r);")),
            ("lib/a.qc", "import \"deep/b.qc\";\n"),
            ("lib/deep/b.qc", "pub fn flip(inout a: qubit) { X(a); }\n"),
        ],
        "
error[import]: module 'b' is not imported
 --> main.qc:5:5
  |
5 |     b::flip(r);
  |     ^^^^^^^
  |
  = hint: add `import \"lib/deep/b.qc\";` at the top
",
    );
}

#[test]
fn a_private_function() {
    shows(
        &[
            (
                "main.qc",
                &program("import \"lib/adders.qc\" as wide;", "wide::carry(r);"),
            ),
            ("lib/adders.qc", ADDERS),
        ],
        "
error[import]: 'carry' is private to `lib/adders.qc`
 --> main.qc:5:5
  |
5 |     wide::carry(r);
  |     ^^^^^^^^^^^
  |
 ::: lib/adders.qc:5:1
  |
5 | fn carry(inout a: qubit) { X(a); }
  | ---------------------------------- without `pub`
  |
  = hint: write `pub fn carry` there, so that other files can call it
",
    );
    let own = program(
        "import std::gates;",
        "gates::_ccz_by_phases(q[0], q[1], q[2]);",
    );
    let shown = errors(&build(&[("main.qc", &own)]));
    assert!(shown.starts_with("error[import]: '_ccz_by_phases' is private to `std::gates`\n"));
    assert!(shown.ends_with("= hint: it only helps the other functions of the library\n"));
}

#[test]
fn a_private_function_in_a_promise() {
    let f = "fn f(inout a: qubit) given 0 expect same as adders::carry { X(a); }\n";
    let main = format!("import \"adders.qc\";\n{f}{MAIN}");
    let shown = errors(&build(&[("main.qc", &main), ("adders.qc", ADDERS)]));
    assert!(
        shown.contains("'carry' is private to `adders.qc`"),
        "{shown}"
    );
    assert!(
        shown.contains(&format!("\n  |{}{}\n", " ".repeat(45), "^".repeat(13))),
        "{shown}"
    );
}

#[test]
fn an_import_cycle_shows_the_way() {
    shows(
        &[
            ("main.qc", &format!("import \"a.qc\";\n{MAIN}")),
            ("a.qc", "import \"lib/b.qc\";\n"),
            ("lib/b.qc", "import std::states;\nimport \"../a.qc\";\n"),
        ],
        "
error[import]: `a.qc` imports itself: `a.qc` -> `lib/b.qc` -> `a.qc`
 --> lib/b.qc:2:8
  |
2 | import \"../a.qc\";
  |        ^^^^^^^^^
  |
  = note: imported at a.qc:1:8
  = note: imported at main.qc:1:8
  = hint: move the functions that both need into a third file
",
    );
    let main = build(&[
        ("main.qc", &format!("import \"a.qc\";\n{MAIN}")),
        ("a.qc", "import \"main.qc\";\n"),
    ]);
    let way = "`main.qc` imports itself: `main.qc` -> `a.qc` -> `main.qc`";
    assert!(errors(&main).contains(way), "{}", errors(&main));
    shows(
        &[("main.qc", &format!("import \"./main.qc\";\n{MAIN}"))],
        "
error[import]: `main.qc` imports itself
 --> main.qc:1:8
  |
1 | import \"./main.qc\";
  |        ^^^^^^^^^^^
  |
  = hint: remove this line. A file can use its own functions without an import
",
    );
}

#[test]
fn two_modules_with_one_name() {
    let imports = "import \"adders.qc\";\nimport \"lib/adders.qc\";\n";
    shows(
        &[
            ("main.qc", &format!("{imports}{MAIN}")),
            ("adders.qc", ADDERS),
            ("lib/adders.qc", ADDERS),
        ],
        "
error[import]: two modules are called 'adders'
 --> main.qc:2:8
  |
1 | import \"adders.qc\";
  |        ----------- first import
2 | import \"lib/adders.qc\";
  |        ^^^^^^^^^^^^^^^
  |
  = hint: give one of them another name: `import \"lib/adders.qc\" as ...;`
",
    );
    // A module of the library and a file, and the same file again.
    for (imports, message, hint) in [
        (
            "import \"states.qc\"; import std::states;",
            "two modules are called 'states'",
            "give one of them another name: `import std::states as ...;`",
        ),
        (
            "import \"states.qc\"; import \"./states.qc\";",
            "'states' is imported twice",
            "remove one of the two imports",
        ),
    ] {
        let main = format!("{imports}\n{MAIN}");
        let shown = errors(&build(&[("main.qc", &main), ("states.qc", "")]));
        assert!(
            shown.starts_with(&format!("error[import]: {message}\n")),
            "{shown}"
        );
        assert!(shown.ends_with(&format!("= hint: {hint}\n")), "{shown}");
    }
}

#[test]
fn an_import_below_a_function() {
    shows(
        &[("main.qc", &format!("{MAIN}import std::states;\n"))],
        "
error[import]: imports have to stand at the top of the file
 --> main.qc:2:8
  |
2 | import std::states;
  |        ^^^^^^^^^^^
  |
  = hint: move this line above the first `fn`, `struct` or `type`
",
    );
}

#[test]
fn a_main_function_in_a_module() {
    shows(
        &[
            ("main.qc", &format!("import \"adders.qc\";\n{MAIN}")),
            ("adders.qc", MAIN),
        ],
        "
error[import]: `adders.qc` has a `main` function
 --> main.qc:1:8
  |
1 | import \"adders.qc\";
  |        ^^^^^^^^^^^
  |
 ::: adders.qc:1:1
  |
1 | fn main() -> int { return 0; }
  | ------------------------------ this one
  |
  = hint: only the program itself has a `main`. Move it into a file of its own
",
    );
}

#[test]
fn a_function_with_a_struct() {
    let types = "struct Pair { a: int, b: int };\ntype Pairs = (Pair, int);\n";
    let f = "pub fn sum(p: Pairs) -> int { return 0; }\n";
    shows(
        &[
            (
                "main.qc",
                &program("import \"pairs.qc\";", "pairs::sum(1);"),
            ),
            ("pairs.qc", &format!("{types}{f}")),
        ],
        "
error[import]: 'sum' uses the `struct` 'Pair' of `pairs.qc`, so other files cannot call it
 --> main.qc:5:5
  |
5 |     pairs::sum(1);
  |     ^^^^^^^^^^
  |
  = hint: a `struct` can only be used in its own file. Pass its fields one by one
",
    );
}

#[test]
fn a_name_that_is_too_long() {
    for (imports, call, hint) in [
        (
            "import std::states;",
            "std::states::ghz3(q)",
            "write `states::ghz3(...)`",
        ),
        (
            "import std::states as s;",
            "std::states::ghz3(q)",
            "write `s::ghz3(...)`",
        ),
        (
            "",
            "std::states::ghz3(q)",
            "add `import std::states;` at the top, and write `states::ghz3(...)`",
        ),
        (
            "import \"a.qc\";",
            "a::b::f(r)",
            "import 'b' in this file, and write `b::f(...)`",
        ),
    ] {
        let main = program(imports, &format!("{call};"));
        let shown = errors(&build(&[("main.qc", &main), ("a.qc", "")]));
        let name = call.split('(').next().unwrap();
        let message = format!(
            "error[import]: `{name}` is too long: only the module and the function belong in a call\n"
        );
        assert!(shown.starts_with(&message), "{shown}");
        assert!(shown.ends_with(&format!("= hint: {hint}\n")), "{shown}");
    }
    let main = program("import std::states;", "std::ghz3(q); std::state::ghz3(q);");
    let shown = errors(&build(&[("main.qc", &main)]));
    assert!(shown.contains("`std` is a library of modules, and has no functions itself"));
    assert!(
        shown.contains("= hint: write `states::ghz3(...)`"),
        "{shown}"
    );
    assert!(shown.contains("`std` has no module 'state'"), "{shown}");
}

#[test]
fn a_name_that_cannot_be_a_module() {
    for (import, message, hint) in [
        (
            "\"2-bit.qc\"",
            "'2-bit' cannot be the name of a module",
            "give it a name that can stand in front of `::`, as in `import \"2-bit.qc\" as m_2_bit;`",
        ),
        (
            "\"for.qc\"",
            "'for' cannot be the name of a module",
            "give it a name that can stand in front of `::`, as in `import \"for.qc\" as m_for;`",
        ),
        (
            "std::states as std",
            "a module cannot be called 'std', which is the library of the compiler",
            "give it another name: `import std::states as ...;`",
        ),
    ] {
        let main = format!("import {import};\n{MAIN}");
        let shown = errors(&build(&[("main.qc", &main), ("2-bit.qc", ""), ("for.qc", "")]));
        assert!(shown.starts_with(&format!("error[import]: {message}\n")), "{shown}");
        assert!(shown.ends_with(&format!("= hint: {hint}\n")), "{shown}");
        // With the name from the hint, it works.
        if let Some(fixed) = hint.split('`').nth(3).filter(|h| h.contains(" as m_")) {
            ok(&[
                ("main.qc", &format!("{fixed}\n{MAIN}")),
                ("2-bit.qc", ""),
                ("for.qc", ""),
            ]);
        }
    }
}

#[test]
fn syntax_errors_say_how_to_import() {
    for (import, message, hint) in [
        (
            "import states;",
            "expected a file or a module of `std` after `import`, found 'states'",
            "write `import \"states.qc\";` for a file, or `import std::states;` for the library",
        ),
        (
            "import std;",
            "expected '::' after `std`, found ';'",
            "name a module of the library, as in `import std::states;`",
        ),
        (
            "import std::states::ghz3;",
            "an import names a module, not a function",
            "write `import std::states;`, and call its functions as `states::name(...)`",
        ),
        (
            "import std::states",
            "expected ';' after the import, found 'fn'",
            "add ';' here",
        ),
        (
            "pub struct P { a: int };",
            "only functions can be `pub`",
            "remove `pub`: a `struct` or `type` can only be used in its own file",
        ),
        (
            "pub qubit q;",
            "expected `fn` after `pub`, found 'qubit'",
            "write `pub fn` in front of a function that other files may call",
        ),
        (
            "fn f(p: states::Pair) -> int { return 0; }",
            "only functions can be used from the module 'states'",
            "define the `struct` or `type` in this file",
        ),
        (
            "fn f() -> int { return states::one; }",
            "expected '(' after 'states::one', found ';'",
            "only functions can be used from another module, as in `states::ghz3(q)`",
        ),
    ] {
        let shown = errors(&build(&[("main.qc", &format!("{import}\n{MAIN}"))]));
        assert!(
            shown.starts_with(&format!("error[syntax]: {message}\n")),
            "{shown}"
        );
        assert!(shown.ends_with(&format!("= hint: {hint}\n")), "{shown}");
        assert_eq!(shown.matches("error[").count(), 1, "{shown}");
    }
}

#[test]
fn a_program_without_a_folder_can_only_import_the_library() {
    let main = format!("import \"adders.qc\";\n{MAIN}");
    let error = Compiler::compile_with_stats(&main, false).unwrap_err();
    assert_eq!(
        error,
        [
            "Import error at line 1:8: This program has only one file\n  \
          hint: Copy the functions into this program. `import std::...` works"
        ]
    );
    let main = program("import std::states;", "states::ghz3(q);");
    let qasm = Compiler::compile_with_stats(&main, false).unwrap().qasm;
    assert!(qasm.contains("h q[0];\ncx q[0], q[1];\ncx q[1], q[2];\n"));
}

/// With only the text of the program, an error does not show wrong lines of it for other files.
#[test]
fn places_in_other_files_need_their_texts() {
    let main = program(
        "import std::gates;",
        "gates::_ccz_by_phases(q[0], q[1], q[2]);",
    );
    let error = &Compiler::build(&main, false).unwrap_err()[0];
    assert_eq!(
        error.render_plain(&main, "main.qc"),
        "error[import]: '_ccz_by_phases' is private to `std::gates`
 --> main.qc:5:5
  |
5 |     gates::_ccz_by_phases(q[0], q[1], q[2]);
  |     ^^^^^^^^^^^^^^^^^^^^^
  |
  = hint: it only helps the other functions of the library
"
    );
}

// -------------------------------------------------------------------------- paths

#[test]
fn the_rules_for_paths_are_the_same_on_every_system() {
    let absolute = "cannot import an absolute path";
    for (path, message) in [
        ("", "the path is empty"),
        ("/etc/a.qc", absolute),
        ("\\a.qc", absolute),
        ("\\\\server\\share\\a.qc", absolute),
        ("\\\\?\\C:\\a.qc", absolute),
        ("C:/a.qc", absolute),
        ("c:\\a.qc", absolute),
        ("c:a.qc", absolute),
        ("file:///a.qc", absolute),
        ("https://example.com/a.qc", absolute),
        ("lib\\a.qc", "write `/` between folders, not `\\`"),
        ("..\\a.qc", "write `/` between folders, not `\\`"),
        (
            "a.qc:stream.qc",
            "`:` cannot be part of a file name on every system",
        ),
        ("a?.qc", "`?` cannot be part of a file name on every system"),
        (
            "a\0.qc",
            "an invisible character cannot be part of a file name on every system",
        ),
        ("lib//a.qc", "`lib//a.qc` has an empty part"),
        ("lib/", "`lib/` has an empty part"),
        ("lib/a", "`lib/a` does not end in `.qc`"),
        ("lib/a.QC", "`lib/a.QC` does not end in `.qc`"),
        ("..", "`..` does not end in `.qc`"),
        (".qc", "`.qc` has no name in front of `.qc`"),
        ("lib/.qc", "`lib/.qc` has no name in front of `.qc`"),
        ("../a.qc", "`../a.qc` is outside the folder of the program"),
        (
            "lib/../../a.qc",
            "`lib/../../a.qc` is outside the folder of the program",
        ),
        (
            "../app/a.qc",
            "`../app/a.qc` is outside the folder of the program",
        ),
        (
            "./../a.qc",
            "`./../a.qc` is outside the folder of the program",
        ),
    ] {
        let main = format!("import \"{path}\";\n{MAIN}");
        let shown = errors(&build(&[("main.qc", &main)]));
        assert!(
            shown.starts_with(&format!("error[import]: {message}\n")),
            "{path}: {shown}"
        );
        assert!(shown.contains("= hint: "), "{shown}");
    }
}

#[test]
fn paths_start_at_the_file_with_the_import() {
    let flip = "pub fn flip(inout a: qubit) { X(a); }\n";
    for path in [
        "../tools/flip.qc",
        "./../tools/./flip.qc",
        "../lib/../tools/flip.qc",
    ] {
        let a = format!("import \"{path}\";\npub fn go(inout a: qubit) {{ flip::flip(a); }}\n");
        let done = ok(&[
            ("main.qc", &program("import \"lib/a.qc\";", "a::go(r);")),
            ("lib/a.qc", &a),
            ("tools/flip.qc", flip),
            // Not this one.
            ("flip.qc", MAIN),
        ]);
        assert!(done.qasm.contains("x r[0];"), "{}", done.qasm);
    }
    // Out of the folder, from a file that lies deeper.
    let main = format!("import \"lib/a.qc\";\n{MAIN}");
    let shown = errors(&build(&[
        ("main.qc", &main),
        ("lib/a.qc", "import \"../../x.qc\";"),
    ]));
    assert!(
        shown.contains("`../../x.qc` is outside the folder of the program"),
        "{shown}"
    );
    let hint =
        "move the file into the folder of `main.qc`, compile a program in a folder above both, or write a `qclang.toml` in that folder";
    assert!(shown.contains(hint), "{shown}");
}

/// A fresh folder with an `app` folder in it, which has these files.
fn app(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join("app").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

/// Compile `main.qc` of a folder. Messages show it as `main.qc`.
fn build_in(folder: &Path) -> Build {
    let program = folder.join("main.qc");
    let text = fs::read_to_string(&program).unwrap();
    let folder = Folder::of(&program).unwrap();
    Compiler::build_files(folder.start("main.qc", &text), &folder, false, true)
}

/// The first error for a program with this import, without its place.
fn error_for(folder: &Path, path: &str) -> String {
    fs::write(
        folder.join("main.qc"),
        format!("import \"{path}\";\n{MAIN}"),
    )
    .unwrap();
    let shown = errors(&build_in(folder));
    let first = shown.lines().next().unwrap().to_string();
    let hint = shown.lines().last().unwrap().trim_start().to_string();
    format!("{first}\n{hint}")
}

#[test]
fn files_on_the_disk_have_to_be_spelled_right() {
    let app = app(
        "modules_spelling",
        &[
            ("lib/adders.qc", ADDERS),
            ("lib/adders.qasm", ""),
            ("Case.qc", ""),
        ],
    )
    .join("app");
    for (path, message, hint) in [
        (
            "lib/adder.qc",
            "cannot find `lib/adder.qc`",
            "the path is relative to `main.qc`. Did you mean `lib/adders.qc`?",
        ),
        (
            "lob/adders.qc",
            "cannot find `lob/adders.qc`",
            "the path is relative to `main.qc`. Did you mean `lib/adders.qc`?",
        ),
        (
            "lib/adders.qc/x.qc",
            "cannot find `lib/adders.qc/x.qc`",
            "the path is relative to `main.qc`. Check the spelling and the folder",
        ),
        (
            "Lib/adders.qc",
            "`Lib/adders.qc` is spelled `lib/adders.qc` on disk",
            "write it in the same way: on some systems, upper and lower case are different files",
        ),
        (
            "case.qc",
            "`case.qc` is spelled `Case.qc` on disk",
            "write it in the same way: on some systems, upper and lower case are different files",
        ),
        // Windows would open these.
        (
            "lib./adders.qc",
            "cannot find `lib./adders.qc`",
            "the path is relative to `main.qc`. Did you mean `lib/adders.qc`?",
        ),
        (
            "nul.qc",
            "cannot find `nul.qc`",
            "the path is relative to `main.qc`. Check the spelling and the folder",
        ),
    ] {
        let expected = format!("error[import]: {message}\n= hint: {hint}");
        assert_eq!(error_for(&app, path), expected);
    }

    fs::write(app.join("lib/bytes.qc"), b"\xff\xfe").unwrap();
    assert_eq!(
        error_for(&app, "lib/bytes.qc"),
        "error[import]: `lib/bytes.qc` is not UTF-8 text\n= hint: save the file as UTF-8"
    );
    fs::create_dir(app.join("folder.qc")).unwrap();
    assert_eq!(
        error_for(&app, "folder.qc"),
        "error[import]: `folder.qc` is a folder, not a file\n= hint: name one of the files in it"
    );
}

#[test]
fn nothing_outside_the_folder_is_read() {
    let dir = app("modules_outside", &[("lib/a.qc", "")]);
    fs::write(dir.join("secret.qc"), "SECRET").unwrap();
    for path in ["../secret.qc", "lib/../../secret.qc", "../missing.qc"] {
        let shown = error_for(&dir.join("app"), path);
        let expected = format!("error[import]: `{path}` is outside the folder of the program\n");
        assert!(shown.starts_with(&expected), "{shown}");
        assert!(!shown.contains("SECRET"));
    }
}

/// `false` if this computer does not let programs make links, as Windows without its developer
/// mode. In CI they always work.
fn link(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    let made = match target.is_dir() {
        true => std::os::windows::fs::symlink_dir(target, link),
        false => std::os::windows::fs::symlink_file(target, link),
    };
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    if let Err(e) = &made {
        assert!(std::env::var_os("CI").is_none(), "cannot make a link: {e}");
        eprintln!("not tested, because this computer does not let programs make links: {e}");
    }
    made.is_ok()
}

#[test]
fn links_do_not_lead_out_of_the_folder() {
    let dir = app("modules_links_out", &[("a.qc", "")]);
    let app = dir.join("app");
    fs::create_dir(dir.join("other")).unwrap();
    fs::write(dir.join("other/secret.qc"), "SECRET").unwrap();
    // The names of the folders start in the same way.
    fs::create_dir(dir.join("app2")).unwrap();
    fs::write(dir.join("app2/secret.qc"), "SECRET").unwrap();
    if !link(&dir.join("other/secret.qc"), &app.join("file.qc")) {
        return;
    }
    assert!(link(&dir.join("other"), &app.join("folder")));
    assert!(link(&dir.join("app2"), &app.join("near")));
    assert!(link(&app.join("folder"), &app.join("again")));
    for path in [
        "file.qc",
        "folder/secret.qc",
        "near/secret.qc",
        "again/secret.qc",
    ] {
        assert_eq!(
            error_for(&app, path),
            format!(
                "error[import]: `{path}` is a link that leads out of the folder of the program\n\
                 = hint: move the file into the folder of `main.qc`, compile a program in a folder above both, or write a `qclang.toml` in that folder"
            )
        );
    }
    // Whether a file exists out there is not told either.
    assert!(error_for(&app, "folder/missing.qc").contains("leads out of the folder"));
}

#[test]
fn a_file_with_two_paths_is_still_one_file() {
    let flip = "pub fn flip(inout a: qubit) given 0 expect 1: 100% { X(a); }\n";
    let main = "import \"lib/flip.qc\";\nimport \"same.qc\" as same;\nimport \"loop/lib/flip.qc\" as third;\n";
    let main = main.to_string() + &program("", "flip::flip(r); same::flip(r); third::flip(r);");
    let app = app(
        "modules_links_inside",
        &[("main.qc", &main), ("lib/flip.qc", flip)],
    )
    .join("app");
    if !link(&app.join("lib/flip.qc"), &app.join("same.qc")) {
        return;
    }
    assert!(link(&app, &app.join("loop")));
    let build = build_in(&app);
    assert!(build.result.is_ok(), "{}", errors(&build));
    assert_eq!(build.sources.files().len(), 2);
    assert_eq!(build.reports.len(), 1);

    // A cycle through a link.
    fs::write(app.join("lib/flip.qc"), "import \"../same.qc\" as me;").unwrap();
    let shown = errors(&build_in(&app));
    assert!(shown.contains("`lib/flip.qc` imports itself"), "{shown}");
}

#[test]
fn a_program_can_itself_be_a_link() {
    let flip = "pub fn flip(inout a: qubit) { X(a); }\n";
    let dir = app("modules_link_main", &[("flip.qc", flip)]);
    let real = dir.join("real.qc");
    fs::write(&real, program("import \"flip.qc\";", "flip::flip(r);")).unwrap();
    if link(&real, &dir.join("app/main.qc")) {
        // The folder is that of the path on the command line.
        let build = build_in(&dir.join("app"));
        assert!(build.result.is_ok(), "{}", errors(&build));
    }
}

// ------------------------------------------------------------------- what a file can do

#[test]
fn a_shared_module_is_read_and_checked_once() {
    let done = build(&[
        (
            "main.qc",
            &program(
                "import \"a.qc\"; import \"b.qc\"; import \"shared.qc\";",
                "a::go(r); b::go(r); shared::flip(r);",
            ),
        ),
        (
            "a.qc",
            "import \"shared.qc\"; pub fn go(inout q: qubit) { shared::flip(q); }",
        ),
        (
            "b.qc",
            "import \"./shared.qc\" as s; import \"a.qc\"; pub fn go(inout q: qubit) { s::flip(q); a::go(q); }",
        ),
        (
            "shared.qc",
            "pub fn flip(inout q: qubit) given 0 expect 1: 100% given 1 expect 0: 100% { X(q); }",
        ),
    ]);
    let names = done.sources.files().iter().map(|file| file.name.as_str());
    assert_eq!(
        names.collect::<Vec<_>>(),
        ["main.qc", "a.qc", "shared.qc", "b.qc"]
    );
    assert_eq!(done.reports.len(), 2);
    let result = done.result.unwrap().unwrap();
    assert_eq!(result.promises.kept, 2);
    assert_eq!(result.qasm.matches("x r[0];").count(), 4);
}

/// A program in several files compiles to the same circuit as in one, with the same registers.
#[test]
fn several_files_give_the_same_circuit_as_one() {
    let twist =
        "fn twist(inout a: qubit, angle: float) { RZ(angle / 2, a); T(a); Sdg(a); SX(a); }\n";
    let spread = "fn spread(inout r: qreg[2], inout b: qubit) -> cbit {
    twist(r[1], 1.5);
    SWAP(r[0], b);
    CSWAP(r[0], r[1], b);
    qubit helper = |0>;
    CRZ(0.25, b, helper);
    return measure(helper);
}
fn pair(a: qubit, b: qubit) -> (qubit, qubit) { CH(a, b); return (a, b); }
fn both(q: Two) -> (cbit, cbit) { return (measure(q[0]), measure(q[1])); }
";
    let types = "type Two = qreg[2];\n";
    let body = "qreg left[2] = |01>;
    qubit right = |0>;
    cbit seen = spread(left, right);
    if (seen == 1) { X(right); } else { twist(right, 0.5); }
    let ends: (qubit, qubit) = pair(right, |1>);
    let bits: (cbit, cbit) = both(left);
    cbit last = measure(ends.1);";
    let one = format!("{types}{twist}{spread}{}", program("", body));

    let public = |text: &str| text.replace("fn ", "pub fn ");
    let in_circuit = |text: &str, names: &[(&str, &str)]| {
        let mut text = text.to_string();
        for (name, path) in names {
            text = text.replace(&format!("{name}("), &format!("{path}("));
        }
        text
    };
    let main = in_circuit(
        body,
        &[
            ("spread", "circuit::spread"),
            ("twist", "t::twist"),
            ("pair", "circuit::pair"),
            ("both", "circuit::both"),
        ],
    );
    let circuit = public(spread).replace("    twist(", "    twist::twist(");
    let files = [
        (
            "main.qc",
            program(
                "import \"lib/circuit.qc\";\nimport \"twist.qc\" as t;",
                &main,
            ),
        ),
        (
            "lib/circuit.qc",
            format!("import \"../twist.qc\";\n{types}{circuit}"),
        ),
        ("twist.qc", public(twist)),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let expected = Compiler::compile_with_stats(&one, false).unwrap_or_else(|e| panic!("{e:?}"));
    let done = ok(&files);
    assert_eq!(done.qasm, expected.qasm);
    assert!(done.qasm.contains("qubit[2] left;"), "{}", done.qasm);
    assert!(done.qasm.contains("bit[1] seen;"), "{}", done.qasm);
}

#[test]
fn each_file_has_names_of_its_own() {
    // Functions, types and structs with the same names in all files.
    let part = |gate: &str, size: usize| {
        format!(
            "struct Data {{ n: int }};
type Reg = qreg[{size}];
fn helper(inout q: Reg, d: Data) {{ {gate}(q[d.n]); }}
pub fn go(inout q: Reg) {{ let d: Data = Data {{ n: {} }}; helper(q, d); }}
",
            size - 1
        )
    };
    let main = part("Z", 4).replace("pub ", "");
    let main = format!(
        "import \"a.qc\"; import \"b.qc\";\n{main}fn main() -> int {{
    qreg two[2] = |00>;
    qreg three[3] = |000>;
    qreg four[4] = |0000>;
    a::go(two);
    b::go(three);
    go(four);
    return 0;
}}"
    );
    let done = ok(&[
        ("main.qc", &main),
        ("a.qc", &part("X", 2)),
        ("b.qc", &part("Y", 3)),
    ]);
    let gates = "\nx two[1];\ny three[2];\nz four[3];\n";
    assert!(done.qasm.ends_with(gates), "{}", done.qasm);
}

#[test]
fn a_function_replaces_a_gate_only_in_its_own_file() {
    let cz = "pub fn cz(inout a: qubit, inout b: qubit) { CNOT(a, b); }\n";
    let own = format!("{cz}pub fn go(inout a: qubit, inout b: qubit) {{ cz(a, b); }}\n");
    let done = ok(&[
        (
            "main.qc",
            &program(
                "import \"own.qc\";",
                "cz(q[0], q[1]); own::go(q[0], q[1]); own::cz(q[1], q[2]);",
            ),
        ),
        ("own.qc", &own),
    ]);
    let gates = "\ncz q[0], q[1];\ncx q[0], q[1];\ncx q[1], q[2];\n";
    assert!(done.qasm.ends_with(gates), "{}", done.qasm);
}

#[test]
fn a_function_replaces_u_only_in_its_own_file() {
    let own = "pub fn U(a: float, b: float, c: float, inout q: qubit) { RX(c, q); }
pub fn go(inout q: qubit) { U(0.1, 0.2, 0.3, q); }
";
    let third = "pub fn turn(inout q: qubit) { U(1, 2, 3, q); }
";
    let done = ok(&[
        (
            "main.qc",
            &program(
                "import \"own.qc\"; import \"third.qc\";",
                "U(0.5, 0.6, 0.7, r); own::go(r); own::U(0.1, 0.2, 0.4, r); third::turn(r);",
            ),
        ),
        ("own.qc", own),
        ("third.qc", third),
    ]);
    let gates = "\np(0.7) r[0];\nry(0.5) r[0];\np(0.6) r[0];\nrx(0.3) r[0];\nrx(0.4) r[0];\np(3) r[0];\nry(1) r[0];\np(2) r[0];\n";
    assert!(done.qasm.ends_with(gates), "{}", done.qasm);
}

/// The names inside an angle belong to the file of the gate, for each of the angles.
#[test]
fn the_angles_of_an_imported_u_can_call_functions() {
    let lib = "fn one() -> float { return 0.1; }
fn two() -> float { return 0.2; }
fn three() -> float { return 0.3; }
pub fn turn(inout q: qubit) { U(one(), two(), three(), q); }
";
    let main = "import \"lib.qc\";
fn one() -> float { return 9.0; }
fn main() -> int { qubit r = |0>; lib::turn(r); RX(one(), r); return 0; }
";
    let done = ok(&[("main.qc", main), ("lib.qc", lib)]);
    let gates = "\np(0.3) r[0];\nry(0.1) r[0];\np(0.2) r[0];\nrx(9) r[0];\n";
    assert!(done.qasm.ends_with(gates), "{}", done.qasm);
}

#[test]
fn the_words_of_modules_can_still_be_names() {
    let main = "fn import(pub: int) -> int { return pub + 1; }
fn pub(as: int) -> int { return as * 2; }
fn std(states: qubit) -> qubit { X(states); return states; }
fn main() -> int {
    let import: int = import(1);
    let pub: int = pub(import);
    let as: int = pub;
    qubit start = |0>;
    let states: qubit = std(start);
    if (as == 4) { Z(states); }
    return 0;
}
";
    let qasm = Compiler::compile_with_stats(main, false).unwrap().qasm;
    assert!(qasm.ends_with("\nx start[0];\nz start[0];\n"), "{qasm}");
}

#[test]
fn pub_changes_nothing_in_its_own_file() {
    let main = program("", "flip(r);") + "fn flip(inout a: qubit) given 0 expect 1: 100% { X(a); }";
    let private = ok(&[("main.qc", &main)]);
    let public = ok(&[("main.qc", &main.replace("fn flip", "pub fn flip"))]);
    assert_eq!(private.qasm, public.qasm);
    assert_eq!(private.promises, public.promises);
}

// ------------------------------------------------- ownership and promises across files

#[test]
fn ownership_works_across_files() {
    let lib = "pub fn two(inout a: qubit, inout b: qubit) { CNOT(a, b); }
pub fn eat(a: qubit) -> cbit { return measure(a); }
pub fn give(a: qubit) -> qubit { H(a); return a; }
";
    for (body, message) in [
        (
            "lib::two(r, r);",
            "qubit 'r' is passed more than once to function 'lib::two'",
        ),
        (
            "lib::two(q[0], q[0]);",
            "qubit 'q[0]' is passed more than once to function 'lib::two'",
        ),
        (
            "cbit c = lib::eat(r); H(r);",
            "use of moved quantum value 'r'",
        ),
        (
            "cbit c = lib::eat(r); lib::two(r, q[0]);",
            "use of moved quantum value 'r'",
        ),
        (
            "lib::two(r);",
            "function 'lib::two' expects 2 arguments, got 1",
        ),
        (
            "lib::two(r, 1);",
            "argument 2 of 'lib::two' ('b') expects qubit, got int",
        ),
        ("lib::two(r, |0>);", ""),
    ] {
        let main = program("import \"lib.qc\";", body);
        let shown = errors(&build(&[("main.qc", &main), ("lib.qc", lib)]));
        assert!(shown.contains(message), "{shown}");
        // It is the caller's mistake.
        assert!(shown.contains(" --> main.qc:5:"), "{shown}");
        // The same as in one file, except for the names.
        let one = body.replace("lib::", "");
        let one = lib.to_string() + &program("", &one);
        let same = Compiler::compile_with_stats(&one, false)
            .unwrap_err()
            .concat();
        let first = shown.lines().next().unwrap();
        let text = first.split_once(": ").unwrap().1.replace("lib::", "");
        assert!(
            same.to_lowercase().contains(&text.to_lowercase()),
            "{text}\n{same}"
        );
    }
    let main = program(
        "import \"lib.qc\";",
        "let r2: qubit = lib::give(r); lib::two(r2, q[0]);",
    );
    ok(&[("main.qc", &main), ("lib.qc", lib)]);
}

/// The warning about qubits without an effect looks into the functions of other files.
#[test]
fn unused_qubits_are_found_across_files() {
    let lib =
        "pub fn reads(inout a: qubit) -> cbit { qubit t = |0>; CNOT(a, t); return measure(t); }
pub fn spins(inout a: qubit) { H(a); }
";
    let one = |body: &str| {
        let main = lib.to_string() + &program("", body);
        Compiler::compile_with_stats(&main, false).map(|_| ())
    };
    let several = |body: &str| {
        let body = body
            .replace("reads(", "lib::reads(")
            .replace("spins(", "lib::spins(");
        let main = program("import \"lib.qc\";", &body);
        let build = build(&[("main.qc", &main), ("lib.qc", lib)]);
        build.result.is_ok()
    };
    for body in [
        "spins(r);",
        "cbit c = reads(r);",
        "spins(r); cbit c = reads(r);",
        "H(r); spins(q[0]); CNOT(q[0], q[1]); cbit c = measure(q[1]);",
    ] {
        assert_eq!(several(body), one(body).is_ok(), "{body}");
    }
}

#[test]
fn a_broken_promise_in_a_module_shows_its_file() {
    shows(
        &[
            (
                "main.qc",
                &program("import std::states;\nimport \"lib/a.qc\";", "a::go(q);"),
            ),
            (
                "lib/a.qc",
                "import std::states as s;
pub fn go(inout q: qreg[3])
    given 000 expect same as s::ghz3
{
    H(q[0]);
    CNOT(q[0], q[1]);
}
",
            ),
        ],
        "
error[promise]: 'go' does not do what it promises
 --> lib/a.qc:3:5
  |
3 |     given 000 expect same as s::ghz3
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = given:    000
  = expected: |000> + |111>
  = actual:   |000> + |110>
  = note:     imported at main.qc:2:8
  = hint:     look for a missing, extra or swapped gate in the function, or correct the promise
",
    );
}

#[test]
fn a_promise_can_name_a_function_of_another_file() {
    let bell = "pub fn bell(inout a: qubit, inout b: qubit) { H(a); CNOT(a, b); }\n";
    let wrong = "pub fn wrong(a: qubit) -> qubit { return a; }\n";
    let main = |other: &str| {
        let f = format!("fn mine(inout a: qubit, inout b: qubit) expect same as lib::{other} {{ H(b); H(a); H(b); CNOT(a, b); }}\n");
        format!("import \"lib.qc\";\n{f}{MAIN}")
    };
    let lib = format!("{bell}{wrong}");
    let done = ok(&[("main.qc", &main("bell")), ("lib.qc", &lib)]);
    assert_eq!(done.promises.kept, 1);
    let shown = errors(&build(&[("main.qc", &main("wrong")), ("lib.qc", &lib)]));
    assert!(shown.contains("'lib::wrong'"), "{shown}");
}

#[test]
fn promises_of_a_module_are_counted_and_unchecked_ones_have_a_warning() {
    let big = "pub fn big(inout q: qreg[21])
    given 000000000000000000000 expect 000000000000000000000: 100%
{
    Z(q[0]);
}
fn small(inout q: qubit) given 0 expect 0: 100% { Z(q); }
";
    let main = format!("import \"big.qc\";\n{MAIN}");
    let build = build(&[("main.qc", &main), ("big.qc", big)]);
    let done = build.result.as_ref().unwrap().as_ref().unwrap();
    // Also those of functions that nobody calls or can call.
    assert_eq!((done.promises.kept, done.promises.unchecked), (1, 1));
    assert_eq!(build.warnings.len(), 1);
    let shown = build.sources.render_plain(&build.warnings[0]);
    assert!(shown.contains(" --> big.qc:2:5\n"), "{shown}");
    assert!(
        shown.contains("= note: imported at main.qc:1:8\n"),
        "{shown}"
    );
    let text = build.sources.text(&build.warnings[0]);
    assert!(text.starts_with("big.qc line 2:5: "), "{text}");
}

#[test]
fn an_error_inside_a_call_shows_both_files() {
    shows(
        &[
            (
                "main.qc",
                &program("import \"lib/turn.qc\";", "turn::by(0, r);"),
            ),
            (
                "lib/turn.qc",
                "pub fn by(n: int, inout a: qubit) {\n    RX(1 / n, a);\n}\n",
            ),
        ],
        "
error[circuit]: division by zero
 --> lib/turn.qc:2:8
  |
2 |     RX(1 / n, a);
  |        ^^^^^
  |
 ::: main.qc:5:5
  |
5 |     turn::by(0, r);
  |     -------------- in this call of 'turn::by'
  |
  = note: imported at main.qc:1:8
  = hint: check that the right side is not 0 before dividing
",
    );
}

#[test]
fn errors_of_a_module_do_not_cause_more_in_the_files_above() {
    let shown = errors(&build(&[
        (
            "main.qc",
            &program("import \"a.qc\";", "a::go(r, missing);"),
        ),
        ("a.qc", "pub fn go(inout a: qubit, n: Nope) { X(b); }\n"),
        ("c.qc", ""),
    ]));
    assert!(shown.contains(" --> a.qc:1:"), "{shown}");
    assert!(!shown.contains(" --> main.qc"), "{shown}");
}

#[test]
fn a_row_of_files_has_an_end() {
    let row = |length: usize| -> Vec<(String, String)> {
        let file = |i: usize| {
            let next = format!("import \"f{}.qc\";\n", i + 1);
            let next = if i + 1 < length { next } else { String::new() };
            let text = format!("{next}pub fn go(inout a: qubit) {{ X(a); }}\n");
            (format!("f{i}.qc"), text)
        };
        let main = program("import \"f0.qc\";", "f0::go(r);");
        let main = ("main.qc".to_string(), main);
        std::iter::once(main).chain((0..length).map(file)).collect()
    };
    let build_row = |length: usize| {
        let files = row(length);
        let files: Vec<_> = files
            .iter()
            .map(|(p, t)| (p.as_str(), t.as_str()))
            .collect();
        build(&files)
    };
    assert!(build_row(200).result.is_ok());
    assert_eq!(
        errors(&build_row(201)),
        "error[import]: more than 200 files import each other in a row
 --> f199.qc:1:8
  |
1 | import \"f200.qc\";
  |        ^^^^^^^^^
  |
  = note: imported at f198.qc:1:8
  = note: imported at f197.qc:1:8
  = note: imported at f196.qc:1:8
  = note: imported through 196 more files
  = note: imported at main.qc:1:8
  = hint: put some of them into one file, or import them from the program
"
    );
}

#[test]
fn a_long_chain_and_a_wide_net_of_files() {
    let names: Vec<String> = (0..200).map(|i| format!("f{i}.qc")).collect();
    let mut files = vec![(
        "main.qc".to_string(),
        program("import \"f0.qc\";", "f0::go(r);"),
    )];
    for (i, name) in names.iter().enumerate() {
        // Every file imports the next few, so there are very many ways through.
        let next = names.iter().enumerate().skip(i + 1).take(4);
        let imports: String = next.map(|(_, n)| format!("import \"{n}\";\n")).collect();
        let body = match i {
            i if i < 40 => format!("f{}::go(a);", i + 1),
            _ => "X(a);".to_string(),
        };
        files.push((
            name.clone(),
            format!("{imports}pub fn go(inout a: qubit) {{ {body} }}\n"),
        ));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let done = ok(&files);
    assert_eq!(done.qasm.matches("x r[0];").count(), 1);
}

#[test]
fn a_file_without_main_is_only_checked() {
    let text = "pub fn flip(inout a: qubit) given 0 expect 1: 100% { X(a); }\n";
    let done = build(&[("flip.qc", text)]);
    assert!(matches!(done.result, Ok(None)));
    assert_eq!(done.reports.len(), 1);
    let broken = text.replace("X(a)", "Z(a)");
    let shown = errors(&build(&[("flip.qc", &broken)]));
    assert!(shown.starts_with("error[promise]: 'flip' does not do what it promises"));
    // Compiling needs a circuit.
    let start = Start::text("flip.qc", text);
    let compiled = Compiler::build_files(start, &Memory(BTreeMap::new()), false, true);
    assert_eq!(
        errors(&compiled),
        "error[circuit]: the program has no `main` function
 --> flip.qc:1:61
  |
1 | pub fn flip(inout a: qubit) given 0 expect 1: 100% { X(a); }
  |                                                             ^
  |
  = hint: compile the program that imports this file. `qclang check` also takes a file without `main`
"
    );
}
