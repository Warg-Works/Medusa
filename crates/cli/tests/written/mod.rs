//! Hold a program against its written form: the same codes, places and operations.
#![allow(dead_code)] // each test uses its own part
use crate::every::{answer, at_line};
use crate::semantics::FILE;
use report::Source;

const DECLARED: &str = "fn gi(a: int) -> int = a
fn gl(a: list[int]) -> int = 0
";
const PARAMS: &str = "d: list[int], s: set[int], c: bool, n: int, m: dict[int, str]";

/// The function `f` with these lines, behind more declarations and with a result type.
pub fn program(declared: &str, result: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}{declared}fn f({PARAMS}){result}:\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

pub fn function(lines: &str) -> String {
    program("", "", lines)
}

/// The same lines with the type of each named value written at its first assignment.
pub fn written(lines: &str, types: &[(&str, &str)]) -> String {
    let mut lines: Vec<_> = lines.lines().map(str::to_owned).collect();
    for (name, ty) in types {
        let start = format!("{name} = ");
        let line = lines
            .iter_mut()
            .find(|line| line.trim_start().starts_with(&start))
            .unwrap_or_else(|| panic!("no assignment of {name}"));
        let at = line.len() - line.trim_start().len() + name.len();
        line.insert_str(at, &format!(": {ty}"));
    }
    lines.join("\n")
}

/// Code, line and characters to the end of the line, which a written type in front
/// does not change.
pub type Said = (&'static str, usize, usize);

pub fn said(source: &str) -> Vec<Said> {
    let found = answer(source);
    assert!(
        !found.modules().contains("none"),
        "{:?} in\n{source}",
        found.undecided
    );
    let mut said: Vec<_> = found
        .messages
        .into_iter()
        .map(|(code, range, _)| {
            let line = at_line(source, range.start).0;
            let rest = source[range.start..].split('\n').next().unwrap();
            (code, line, rest.chars().count())
        })
        .collect();
    said.sort();
    said
}

/// Line, kind and type of each operation.
pub fn recorded(text: &str) -> Vec<(usize, &'static str, Option<String>)> {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    let mut found: Vec<_> = check::types(&source, &parsed)
        .operations()
        .into_iter()
        .map(|o| (at_line(text, o.range.start as usize).0, o.kind, o.ty))
        .collect();
    found.sort();
    found
}

pub fn codes(said: &[Said]) -> Vec<&'static str> {
    said.iter().map(|one| one.0).collect()
}

/// Both programs have the same messages at the same places, and the same operations.
pub fn same(open: &str, full: &str) {
    assert_eq!(said(open), said(full), "written form:\n{full}open:\n{open}");
    assert_eq!(
        recorded(open),
        recorded(full),
        "written form:\n{full}open:\n{open}"
    );
}

/// The written form gives these codes, and the open program answers as it does.
pub fn answers(lines: &str, types: &[(&str, &str)], expected: &[&str]) {
    let full = function(&written(lines, types));
    assert_eq!(codes(&said(&full)), expected, "the written form:\n{full}");
    same(&function(lines), &full);
}
