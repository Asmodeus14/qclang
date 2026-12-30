//! Errors and warnings, and how they are shown.
//!
//! ```text
//! error[ownership]: qubit 'q' used after measurement
//!  --> bell.qc:5:7
//!   |
//! 4 |     cbit c = measure(q);
//!   |                      - measured here
//! 5 |     H(q);
//!   |       ^
//!   |
//!   = hint: ...
//! ```
//!
//! Every phase reports a [`Diagnostic`]. [`Diagnostic::render`] shows it with the source line, and
//! `Display` gives the same facts as plain text without the source. For a program with several
//! files, [`Sources`] does both.

use crate::ast::Span;
use crate::lexer::Token;
use anstyle::{AnsiColor, Style};
use logos::Logos;
use std::fmt::{self, Write};
use std::ops::Range;
use unicode_width::UnicodeWidthChar;

pub const ERROR: Style = AnsiColor::Red.on_default().bold();
pub const WARNING: Style = AnsiColor::Yellow.on_default().bold();
pub const GOOD: Style = AnsiColor::Green.on_default().bold();
pub const BOLD: Style = Style::new().bold();
/// Line numbers and everything else that frames the source.
const FRAME: Style = AnsiColor::Cyan.on_default().bold();

const ISSUES: &str = "https://github.com/Asmodeus14/qclang/issues";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// The phase that found a problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Lexer,
    Parser,
    /// Reading `qclang.toml`.
    Project,
    /// Finding other files and their functions.
    Import,
    Analyzer,
    Ownership,
    Lowering,
    /// The ownership rules, checked again on the unrolled circuit.
    Verifier,
    Promise,
    /// A bug in the compiler; the text says where.
    Internal(&'static str),
}

impl Phase {
    /// The word in brackets: `error[ownership]`.
    pub fn tag(self) -> &'static str {
        match self {
            Phase::Lexer | Phase::Parser => "syntax",
            Phase::Project => "project",
            Phase::Import => "import",
            Phase::Analyzer => "semantic",
            Phase::Ownership | Phase::Verifier => "ownership",
            Phase::Lowering => "circuit",
            Phase::Promise => "promise",
            Phase::Internal(_) => "internal",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Phase::Lexer => "Lexical error",
            Phase::Parser => "Syntax error",
            Phase::Project => "Project error",
            Phase::Import => "Import error",
            Phase::Analyzer | Phase::Ownership => "Semantic error",
            Phase::Lowering => "Lowering error",
            Phase::Verifier => "IR verification error",
            Phase::Promise => "Promise error",
            Phase::Internal(name) => name,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub phase: Phase,
    pub message: String,
    /// What `related` says, for the plain text.
    pub detail: String,
    /// The place to underline. A bug in the compiler has none, and neither has a file that cannot
    /// be read.
    pub span: Option<Span>,
    /// Other places that matter, such as the measurement that consumed a qubit.
    pub related: Vec<(Span, String)>,
    /// Named facts such as `expected` and `actual`, in the order in which they are shown.
    pub notes: Vec<(&'static str, String)>,
    pub hint: Option<String>,
}

impl Diagnostic {
    pub fn error(
        phase: Phase,
        span: &Span,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Error,
            phase,
            message: message.into(),
            detail: String::new(),
            span: Some(span.clone()),
            related: Vec::new(),
            notes: Vec::new(),
            hint: Some(hint.into()),
        }
    }

    pub fn warning(
        phase: Phase,
        span: &Span,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(phase, span, message, hint)
        }
    }

    /// Something that must not happen, whatever the program looks like.
    pub fn internal(phase: &'static str, message: impl Into<String>) -> Self {
        let hint = format!(
            "This is a bug in the compiler. Please report it with the source file: {ISSUES}"
        );
        Self {
            span: None,
            ..Self::error(Phase::Internal(phase), &Span::default(), message, hint)
        }
    }

    /// Also point at `span`. `detail` says the same in the plain text.
    pub fn relate(mut self, span: &Span, label: &str, detail: impl Into<String>) -> Self {
        self.related.push((span.clone(), label.to_string()));
        self.detail += &detail.into();
        self
    }

    /// Show the problem with its source lines, in colour. Print it through `anstream`, which
    /// removes the colours where they are not wanted. Places in other files are left out:
    /// [`Sources::render`] shows them.
    pub fn render(&self, source: &str, file: &str) -> String {
        Sources::single(file, source).render(self)
    }

    /// Like [`Diagnostic::render`], without colours.
    pub fn render_plain(&self, source: &str, file: &str) -> String {
        Sources::single(file, source).render_plain(self)
    }

    fn show(&self, sources: &Sources, paint: fn(Style) -> Style) -> String {
        let (word, color) = match self.severity {
            Severity::Error => ("error", paint(ERROR)),
            Severity::Warning => ("warning", paint(WARNING)),
        };
        let (bold, frame) = (paint(BOLD), paint(FRAME));
        let tag = self.phase.tag();
        let message = tidy(&self.message);
        let mut out = format!("{color}{word}[{tag}]{color:#}{bold}: {message}{bold:#}\n");

        // The places in each file, first those in the file of the problem.
        let mut files: Vec<(&SourceFile, SourceMap, Vec<_>)> = Vec::new();
        let related = self.related.iter().map(|(span, label)| (span, Some(label)));
        let places = self.span.iter().map(|span| (span, None));
        for (span, label) in places.chain(related.filter(|_| self.span.is_some())) {
            let Some(file) = sources.files.get(span.file) else {
                continue;
            };
            let known = files.iter().position(|(f, _, _)| std::ptr::eq(*f, file));
            let known = known.unwrap_or_else(|| {
                files.push((file, SourceMap::of(file), Vec::new()));
                files.len() - 1
            });
            let (_, map, marks) = &mut files[known];
            marks.push((map.mark(span), label));
        }
        let lines = files.iter().flat_map(|(_, _, marks)| marks);
        let gutter = lines.map(|(m, _)| m.line).max();
        let gutter = gutter.map_or(0, |line| line.to_string().len());
        let bar = format!("{:gutter$} {frame}|{frame:#}", "");
        let has_place = !files.is_empty();
        for (i, (file, map, mut marks)) in files.into_iter().enumerate() {
            let place = marks[0].0.clone();
            // The caret goes directly under its line.
            marks.sort_by_key(|(mark, label)| (mark.line, label.is_some(), mark.column));

            let arrow = if i == 0 { "-->" } else { ":::" };
            if i > 0 {
                out += &format!("{bar}\n");
            }
            out += &format!(
                "{:gutter$}{frame}{arrow}{frame:#} {}:{}:{}\n{bar}\n",
                "",
                clean(&file.name),
                place.line,
                place.column
            );
            let mut shown = None;
            for (mark, label) in marks {
                if shown != Some(mark.line) {
                    if shown.is_some_and(|line| line + 1 < mark.line) {
                        out += &format!("{frame}...{frame:#}\n");
                    }
                    let text = clean(map.line(mark.line));
                    let space = if text.is_empty() { "" } else { " " };
                    out += &format!("{frame}{:>gutter$} |{frame:#}{space}{text}\n", mark.line);
                    shown = Some(mark.line);
                }
                let (indent, width) = map.cells(&mark);
                let (sign, style) = match label {
                    None => ("^", color),
                    Some(_) => ("-", frame),
                };
                let label = label.map(|l| format!(" {l}")).unwrap_or_default();
                let line = sign.repeat(width);
                out += &format!("{bar} {:indent$}{style}{line}{label}{style:#}\n", "");
            }
        }

        let hint = self.hint.iter().map(|hint| ("hint", tidy(hint)));
        let notes = self.notes.iter().map(|(name, text)| (*name, clean(text)));
        let way = self.span.iter().flat_map(|span| sources.way_to(span.file));
        let way = way.map(|text| ("note", clean(&text)));
        let notes: Vec<_> = notes.chain(way).chain(hint).collect();
        if has_place && !notes.is_empty() {
            out += &format!("{bar}\n");
        }
        let width = notes.iter().map(|(name, _)| name.len()).max().unwrap_or(0) + 1;
        for (name, text) in notes {
            let style = match name {
                "expected" => paint(GOOD),
                "actual" => paint(ERROR),
                _ => bold,
            };
            let name = format!("{name}:");
            out += &format!(
                "{:gutter$} {frame}={frame:#} {style}{name:width$}{style:#} {text}\n",
                ""
            );
        }
        out
    }
}

impl Diagnostic {
    /// `file` is only named if it is not the program itself.
    fn text(&self, f: &mut impl Write, file: Option<&str>) -> fmt::Result {
        let file = file.map(|file| format!("{} ", clean(file)));
        let file = file.unwrap_or_default();
        match (&self.span, self.severity) {
            (Some(span), Severity::Error) => {
                let name = self.phase.name();
                let of = if file.is_empty() { "" } else { "in " };
                write!(
                    f,
                    "{name} {of}{file}at line {}:{}: ",
                    span.line, span.column
                )?;
            }
            (Some(span), Severity::Warning) => {
                write!(f, "{file}line {}:{}: ", span.line, span.column)?
            }
            (None, _) => write!(f, "{}: ", self.phase.name())?,
        }
        write!(f, "{}{}", self.message, self.detail)?;
        for (name, text) in &self.notes {
            write!(f, "\n  {:<9} {}", format!("{}:", name), text)?;
        }
        match &self.hint {
            Some(hint) => write!(f, "\n  hint: {}", hint),
            None => Ok(()),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.text(f, None)
    }
}

/// One file of a program.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourceFile {
    /// As messages show it.
    pub name: String,
    pub text: String,
    /// The first import that led to it. The program itself has none.
    pub imported: Option<Span>,
    /// Not a program, but `qclang.toml`. The spans in it count bytes and not tokens.
    pub manifest: bool,
}

/// The files of a program, numbered as in [`Span::file`]. The program itself is number 0.
#[derive(Debug, Clone, PartialEq)]
pub struct Sources {
    files: Vec<SourceFile>,
}

impl Sources {
    /// A program without other files.
    pub fn single(name: &str, text: &str) -> Self {
        let file = SourceFile {
            name: name.to_string(),
            text: text.to_string(),
            ..SourceFile::default()
        };
        Self { files: vec![file] }
    }

    /// The number of the new file.
    pub fn add(&mut self, file: SourceFile) -> usize {
        self.files.push(file);
        self.files.len() - 1
    }

    pub fn files(&self) -> &[SourceFile] {
        &self.files
    }

    /// The file with a number that [`Sources::add`] has given to it.
    pub fn file(&self, number: usize) -> &SourceFile {
        &self.files[number]
    }

    /// Show a problem with its source lines, in colour. Print it through `anstream`, which removes
    /// the colours where they are not wanted.
    pub fn render(&self, diagnostic: &Diagnostic) -> String {
        diagnostic.show(self, |style| style)
    }

    /// Like [`Sources::render`], without colours.
    pub fn render_plain(&self, diagnostic: &Diagnostic) -> String {
        diagnostic.show(self, |_| Style::new())
    }

    /// The same facts as plain text, without the source lines.
    pub fn text(&self, diagnostic: &Diagnostic) -> String {
        let other = diagnostic.span.as_ref().map(|span| span.file);
        let other = other.filter(|file| *file != 0);
        let mut out = String::new();
        let _ = diagnostic.text(&mut out, other.map(|file| self.file(file).name.as_str()));
        out
    }

    /// Where the file was imported, where the file with that import was imported, and so on. The
    /// middle of a long way is left out.
    fn way_to(&self, file: usize) -> Vec<String> {
        let mut way = Vec::new();
        let mut next = self.files.get(file).and_then(|f| f.imported.as_ref());
        while let Some(span) = next.filter(|_| way.len() < self.files.len()) {
            let from = self.file(span.file);
            way.push(format!(
                "imported at {}:{}:{}",
                from.name, span.line, span.column
            ));
            next = from.imported.as_ref();
        }
        if way.len() > 6 {
            let more = way.len() - 4;
            way.splice(
                3..way.len() - 1,
                [format!("imported through {more} more files")],
            );
        }
        way
    }
}

/// `line 5`, or `line 5 of another file`, for the plain text.
pub(crate) fn line_of(line: usize, same_file: bool) -> String {
    match same_file {
        true => format!("line {line}"),
        false => format!("line {line} of another file"),
    }
}

/// A sentence as it follows `error:`, without a capital letter. Names keep theirs.
fn tidy(text: &str) -> String {
    let mut text = clean(text);
    let word = text.split(' ').next().unwrap_or("");
    let is_name = word.chars().skip(1).any(char::is_uppercase);
    let is_letter = word.len() == 1 && word != "A";
    if !is_name && !is_letter {
        if let Some(first) = text.get_mut(..1) {
            first.make_ascii_lowercase();
        }
    }
    text
}

/// Source text can hold characters that a terminal would obey instead of showing them.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\t' => out += TAB,
            c if is_hidden(c) => out.push(char::REPLACEMENT_CHARACTER),
            c => out.push(c),
        }
    }
    out
}

const TAB: &str = "    ";

/// Control characters, and those that change the direction of the text.
fn is_hidden(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// How many columns of a terminal `clean` fills with `text`.
fn cells(text: &str) -> usize {
    let cell = |c| match c {
        '\t' => TAB.len(),
        c if is_hidden(c) => 1,
        c => c.width().unwrap_or(0),
    };
    text.chars().map(cell).sum()
}

/// A part of one line. Lines and columns count from 1, in characters.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub line: usize,
    pub column: usize,
    /// In bytes, from the start of the source. Empty where something is missing.
    pub range: Range<usize>,
}

/// Finds the text that a [`Span`] covers.
pub struct SourceMap<'a> {
    source: &'a str,
    /// Where each line starts.
    lines: Vec<usize>,
    /// The tokens, numbered as the parser counts them.
    tokens: Vec<Range<usize>>,
    /// Text that is no token.
    errors: Vec<Range<usize>>,
    /// Whether spans count bytes and not tokens.
    bytes: bool,
}

impl<'a> SourceMap<'a> {
    pub fn new(source: &'a str) -> Self {
        let (mut tokens, mut errors) = (Vec::new(), Vec::new());
        for (token, range) in Token::lexer(source).spanned() {
            match token {
                Ok(_) => tokens.push(range),
                Err(_) => errors.push(range),
            }
        }
        let breaks = source.match_indices('\n').map(|(i, _)| i + 1);
        Self {
            source,
            lines: std::iter::once(0).chain(breaks).collect(),
            tokens,
            errors,
            bytes: false,
        }
    }

    fn of(file: &'a SourceFile) -> Self {
        Self {
            bytes: file.manifest,
            ..Self::new(&file.text)
        }
    }

    fn line_range(&self, line: usize) -> Range<usize> {
        let end = self.source.len();
        let start = self.lines.get(line.max(1) - 1).copied().unwrap_or(end);
        let next = self.lines.get(line.max(1)).map_or(end, |next| next - 1);
        let text = &self.source[start..next.max(start)];
        start..start + text.trim_end_matches('\r').len()
    }

    fn line(&self, line: usize) -> &'a str {
        &self.source[self.line_range(line)]
    }

    fn offset(&self, line: usize, column: usize) -> usize {
        let range = self.line_range(line);
        let mut chars = self.source[range.clone()].char_indices();
        let found = chars.nth(column.max(1) - 1);
        found.map_or(range.end, |(i, _)| range.start + i)
    }

    fn token_at(&self, offset: usize) -> Option<&Range<usize>> {
        let mut all = self.tokens.iter().chain(&self.errors);
        all.find(|range| range.contains(&offset))
    }

    /// What to underline: everything in the span, up to the end of its first line.
    /// The part of a span that is underlined.
    pub fn mark(&self, span: &Span) -> Mark {
        let line = self.line_range(span.line);
        let start = self.offset(span.line, span.column);
        if self.bytes {
            let mut end = span.end.clamp(start, line.end);
            while !self.source.is_char_boundary(end) {
                end += 1;
            }
            return Mark {
                line: span.line.max(1),
                column: span.column.max(1),
                range: start..end,
            };
        }
        let first = self.token_at(start).map_or(start, |token| token.end);
        let inside = self.tokens.iter().take(span.end).rev();
        let last = inside
            .take_while(|token| token.start > start)
            .filter(|token| token.start < line.end)
            // The end of a statement, or the start of a body.
            .find(|token| !matches!(&self.source[(*token).clone()], ";" | "{"));
        Mark {
            line: span.line.max(1),
            column: span.column.max(1),
            range: start..last.map_or(first, |token| token.end).min(line.end),
        }
    }

    /// The columns of a terminal before a mark, and those that it covers.
    fn cells(&self, mark: &Mark) -> (usize, usize) {
        let line = self.line_range(mark.line);
        // The end of a line can be marked too, for something that is missing there.
        let width = cells(&self.source[mark.range.clone()]).max(1);
        (cells(&self.source[line.start..mark.range.start]), width)
    }

    /// The column after the token at a position.
    pub(crate) fn column_after(&self, line: usize, column: usize) -> usize {
        let token = self.token_at(self.offset(line, column));
        let text = token.map_or("", |token| &self.source[token.clone()]);
        column + text.chars().count()
    }
}

/// The candidate that `name` was probably meant to be.
pub fn closest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (name.chars().count() / 3).max(1);
    let near = candidates.into_iter().filter(|c| *c != name);
    let near = near.map(|c| (edits(&name.to_lowercase(), &c.to_lowercase()), c));
    // By name too, because the candidates can come in any order.
    let (distance, best) = near.min()?;
    (distance <= limit && best.len() > distance).then_some(best)
}

/// How many letters have to be changed, added, removed or swapped with the next one to turn `a`
/// into `b`.
fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    // `table[i][j]` is the answer for the first `i` letters of `a` and `j` letters of `b`.
    let mut table = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            table[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let change = table[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
                let mut best = change.min(table[i - 1][j] + 1).min(table[i][j - 1] + 1);
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    best = best.min(table[i - 2][j - 2] + 1);
                }
                best
            };
        }
    }
    table[a.len()][b.len()]
}

/// `1 error`, `2 errors`.
pub fn plural(n: usize, what: &str) -> String {
    format!("{} {}{}", n, what, if n == 1 { "" } else { "s" })
}

/// `text` as a list: `a, b and 3 more`.
pub fn some_of(names: &[&str]) -> String {
    let mut out = names[..names.len().min(6)].join(", ");
    if names.len() > 6 {
        let _ = write!(out, " and {} more", names.len() - 6);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(diagnostic: &Diagnostic, source: &str) -> String {
        diagnostic.render_plain(source, "x.qc")
    }

    fn at(line: usize, column: usize, end: usize) -> Diagnostic {
        let span = Span::new(line, column, 0, end);
        Diagnostic::error(Phase::Ownership, &span, "Some reason", "Do this")
    }

    #[test]
    fn a_problem_is_shown_with_its_line() {
        assert_eq!(
            plain(&at(2, 5, 0), "fn f() {\n    H(q);\n}\n"),
            "error[ownership]: some reason
 --> x.qc:2:5
  |
2 |     H(q);
  |     ^
  |
  = hint: do this
"
        );
    }

    #[test]
    fn sentences_start_small_but_names_do_not_change() {
        for (text, expected) in [
            ("Some reason", "some reason"),
            ("A gate", "a gate"),
            ("An `if`", "an `if`"),
            ("OpenQASM 3 cannot do this", "OpenQASM 3 cannot do this"),
            ("RX needs an angle", "RX needs an angle"),
            ("H needs a qubit", "H needs a qubit"),
            ("'X' is unknown", "'X' is unknown"),
            ("\u{c4}rger", "\u{c4}rger"),
            ("", ""),
        ] {
            assert_eq!(tidy(text), expected);
        }
    }

    #[test]
    fn the_caret_is_directly_under_its_line() {
        let first = Span::new(1, 6, 0, 0);
        let d = at(1, 9, 0).relate(&first, "first used here", "");
        let text = plain(&d, "CNOT(q, q);");
        let expected = "1 | CNOT(q, q);\n  |         ^\n  |      - first used here\n";
        assert!(text.contains(expected), "{}", text);
    }

    #[test]
    fn a_span_is_underlined_up_to_the_end_of_its_first_line() {
        // Tokens: H ( q [ 1 ] ) ; X
        let source = "H(q[1]); X";
        let marked = |end| {
            let text = plain(&at(1, 1, end), source);
            text.lines().nth(4).unwrap().matches('^').count()
        };
        assert_eq!(marked(0), 1);
        assert_eq!(marked(6), "H(q[1]".len());
        // Without the semicolon.
        assert_eq!(marked(8), "H(q[1])".len());
        let text = plain(&at(1, 1, 99), "if (c == 1) {\n    X(q);\n}");
        assert!(text.contains("\n  | ^^^^^^^^^^^\n"), "{}", text);
    }

    #[test]
    fn other_places_are_shown_in_order() {
        let first = Span::new(1, 9, 0, 0);
        let d = at(12, 3, 0).relate(&first, "measured here", " (measured at line 1)");
        let source = "measure(q);\n".to_string() + &"\n".repeat(10) + "H(q);";
        assert_eq!(
            plain(&d, &source),
            "error[ownership]: some reason
  --> x.qc:12:3
   |
 1 | measure(q);
   |         - measured here
...
12 | H(q);
   |   ^
   |
   = hint: do this
"
        );
        assert_eq!(
            d.to_string(),
            "Semantic error at line 12:3: Some reason (measured at line 1)\n  hint: Do this"
        );
    }

    #[test]
    fn two_places_on_one_line_get_their_own_underlines() {
        let d = at(1, 14, 0).relate(&Span::new(1, 9, 0, 0), "measured here", "");
        let text = plain(&d, "measure(q); H(q);");
        assert!(
            text.contains("  |              ^\n  |         - measured here\n"),
            "{}",
            text
        );
    }

    #[test]
    fn the_underline_fits_tabs_and_wide_letters() {
        let text = plain(&at(1, 4, 0), "\té量H(q);");
        // 4 for the tab, 1 and 2 for the letters.
        assert!(
            text.contains("1 |     é量H(q);\n  |        ^\n"),
            "{}",
            text
        );
    }

    #[test]
    fn characters_that_control_a_terminal_are_not_printed() {
        let mut d = at(1, 5, 0);
        d.message = "bad \u{1b}[31m".to_string();
        d.notes.push(("actual", "\u{1b}]0;title\u{7}".to_string()));
        let text = d.render_plain("/*\u{1b}[2J\u{202e}*/", "x\u{1b}.qc");
        assert!(!text.contains('\u{1b}'));
        for part in ["bad \u{fffd}[31m", "\u{fffd}[2J\u{fffd}*/", "x\u{fffd}.qc"] {
            assert!(text.contains(part), "{:?}", text);
        }
    }

    #[test]
    fn positions_outside_the_source_do_no_harm() {
        for source in ["", "\n", "\r\n", "x", "é\r\ny"] {
            for (line, column) in [(0, 0), (1, 1), (1, 9), (2, 1), (9, 9)] {
                for end in [0, 1, 99] {
                    assert!(plain(&at(line, column, end), source).contains('^'));
                }
            }
        }
    }

    #[test]
    fn facts_are_lined_up() {
        let mut d = at(1, 1, 0);
        d.notes = vec![
            ("expected", "|1>".to_string()),
            ("actual", "|0>".to_string()),
        ];
        let text = plain(&d, "x");
        assert!(
            text.ends_with("  = expected: |1>\n  = actual:   |0>\n  = hint:     do this\n"),
            "{}",
            text
        );
        assert!(d
            .to_string()
            .ends_with("\n  expected: |1>\n  actual:   |0>\n  hint: Do this"));
    }

    #[test]
    fn a_similar_name_is_suggested() {
        let names = ["theta", "qubits", "H", "result"];
        assert_eq!(closest("thetta", names), Some("theta"));
        assert_eq!(closest("Result", names), Some("result"));
        assert_eq!(closest("qubit", names), Some("qubits"));
        // Swapped letters are one mistake.
        assert_eq!(closest("thtea", names), Some("theta"));
        assert_eq!(closest("alpha", ["theta"]), None);
        // One letter can be anything.
        assert_eq!(closest("q", names), None);
    }
}
