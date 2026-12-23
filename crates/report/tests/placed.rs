//! A message with a place in a file is written as text and as JSON.
//! @spec NFR-2

use report::{Diagnostic, Position, Severity, Source, Span};
use serde_json::{Value, json};
use std::ops::Range;
use std::sync::Arc;

/// The example of the format in contracts.md.
const RETYPED: &str = "\
fn main():
    num: int = 5
    old = borrow read num
    num = f32(num)
    print(old)
";

fn span(source: &Arc<Source>, range: Range<u32>) -> Span {
    Span::new(source, range)
}

fn retyped() -> Diagnostic {
    let source = Source::new("src/main.dusa", RETYPED);
    Diagnostic::error("M3102", "Cannot replace num while old borrows it")
        .at(span(&source, 58..72))
        .with_related("loan begins", span(&source, 38..53))
        .with_related("last use", span(&source, 83..86))
        .with_cause("A replacement ends the old value, which old still reads.")
        .with_help("Move the conversion after the last use of old.")
}

/// The text of an error with this span and nothing else, without its first line.
fn shown(name: &str, text: &str, range: Range<u32>) -> String {
    let source = Source::new(name, text);
    let diagnostic = Diagnostic::error("M1012", "Expected a name").at(span(&source, range));
    let text = diagnostic.text();
    let (first, rest) = text.split_once('\n').unwrap();
    assert_eq!(first, "error[M1012]: Expected a name");
    rest.to_string()
}

fn parsed(diagnostic: &Diagnostic) -> Value {
    let line = diagnostic.json();
    assert!(!line.contains(['\n', '\r']), "JSON Lines need one line");
    serde_json::from_str(&line).unwrap()
}

#[test]
fn text_is_the_example_of_the_format() {
    assert_eq!(
        retyped().text(),
        "\
error[M3102]: Cannot replace num while old borrows it
  --> src/main.dusa:4:5
   |
 4 |     num = f32(num)
   |     ^^^^^^^^^^^^^^
  loan begins  src/main.dusa:3:11  old = borrow read num
  last use     src/main.dusa:5:11  print(old)
  cause: A replacement ends the old value, which old still reads.
  help: Move the conversion after the last use of old."
    );
}

#[test]
fn json_is_the_example_of_the_format() {
    let at = |line, column, offset| json!({"line": line, "column": column, "offset": offset});
    let span =
        |start: Value, end: Value| json!({"file": "src/main.dusa", "start": start, "end": end});
    assert_eq!(
        parsed(&retyped()),
        json!({
            "schema": 1, "kind": "diagnostic", "code": "M3102", "severity": "error",
            "message": "Cannot replace num while old borrows it",
            "cause": "A replacement ends the old value, which old still reads.",
            "span": span(at(4, 5, 58), at(4, 19, 72)),
            "related": [
                {"label": "loan begins", "span": span(at(3, 11, 38), at(3, 26, 53))},
                {"label": "last use", "span": span(at(5, 11, 83), at(5, 14, 86))}
            ],
            "help": [{"message": "Move the conversion after the last use of old.", "edits": []}]
        })
    );
}

#[test]
fn a_warning_says_so() {
    let source = Source::new("a.dusa", "x = 1\n");
    let warning = Diagnostic::warning("M1014", "Unused").at(span(&source, 0..1));
    assert!(matches!(warning.severity, Severity::Warning));
    assert!(warning.text().starts_with("warning[M1014]: Unused\n"));
    assert_eq!(parsed(&warning)["severity"], "warning");
}

#[test]
fn a_column_counts_scalars_and_an_offset_counts_bytes() {
    // é has two bytes, € three, the snake four.
    let source = Source::new("a.dusa", "é€🐍 = x\r\nñ = 2");
    for (offset, line, column) in [
        (0, 1, 1),
        (2, 1, 2),
        (5, 1, 3),
        (9, 1, 4),
        (12, 1, 7),
        (15, 2, 1),
        (17, 2, 2),
        (21, 2, 6),
    ] {
        assert_eq!(
            source.position(offset),
            Position { line, column },
            "{offset}"
        );
    }
    assert_eq!(
        shown("a.dusa", "é€🐍 = x\r\n", 12..13),
        "  --> a.dusa:1:7\n   |\n 1 | é€🐍 = x\n   |       ^"
    );
}

#[test]
fn an_empty_span_points_at_one_place() {
    assert_eq!(
        shown("a.dusa", "x =\n", 3..3),
        "  --> a.dusa:1:4\n   |\n 1 | x =\n   |    ^"
    );
    assert_eq!(
        shown("a.dusa", "x =\n", 4..4),
        "  --> a.dusa:2:1\n   |\n 2 |\n   | ^"
    );
    assert_eq!(
        shown("a.dusa", "", 0..0),
        "  --> a.dusa:1:1\n   |\n 1 |\n   | ^"
    );
}

#[test]
fn a_span_over_several_lines_marks_the_first() {
    assert_eq!(
        shown("a.dusa", "a = foo(1,\r\n    2)\r\n", 4..18),
        "  --> a.dusa:1:5\n   |\n 1 | a = foo(1,\n   |     ^^^^^^"
    );
}

#[test]
fn the_margin_grows_with_the_line_number() {
    let text = "\n".repeat(99) + "x = 1\n";
    assert_eq!(
        shown("a.dusa", &text, 99..100),
        "  --> a.dusa:100:1\n     |\n 100 | x = 1\n     | ^"
    );
}

#[test]
fn a_control_character_cannot_move_the_markers_or_color_the_terminal() {
    assert_eq!(
        shown("a\u{1b}b.dusa", "\tx\u{1b}[31m = y", 9..10),
        "  --> a b.dusa:1:10\n   |\n 1 |  x [31m = y\n   |          ^"
    );
    let source = Source::new("a.dusa", "\ta\u{7}b\n");
    let related = Diagnostic::error("M1012", "No").with_related("here", span(&source, 1..2));
    assert_eq!(related.text(), "error[M1012]: No\n  here  a.dusa:1:2  a b");
}

#[test]
fn related_places_stand_below_each_other() {
    let source = Source::new("long/name.dusa", "x\n".repeat(12));
    let diagnostic = Diagnostic::error("M4210", "Two traits provide reset")
        .with_related("candidate", span(&source, 0..1))
        .with_related("a", span(&source, 22..23));
    assert_eq!(
        diagnostic.text(),
        "error[M4210]: Two traits provide reset\n  \
         candidate  long/name.dusa:1:1   x\n  \
         a          long/name.dusa:12:1  x"
    );
}

#[test]
fn a_windows_line_break_at_the_end_of_a_cause_is_dropped() {
    let linker = Diagnostic::error("M6004", "ld.lld failed\r\n")
        .with_cause("first\r\nsecond\r\n")
        .with_help("Again\r\n");
    assert_eq!(
        linker.text(),
        "error[M6004]: ld.lld failed\n  cause: first\n    second\n  help: Again"
    );
}
