//! Messages come in one order, at most 100 of a kind, and the summary counts all.
//! @spec NFR-2

use report::{Diagnostic, Source, Span, write};
use serde_json::{Value, json};
use std::sync::Arc;

fn at(source: &Arc<Source>, code: &'static str, offset: u32) -> Diagnostic {
    Diagnostic::error(code, format!("{code} at {offset}")).at(Span::new(source, offset..offset + 1))
}

fn text(diagnostics: Vec<Diagnostic>) -> String {
    let mut out = Vec::new();
    write(diagnostics, false, 1, &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn json_lines(diagnostics: Vec<Diagnostic>, exit: i32) -> Vec<Value> {
    let mut out = Vec::new();
    write(diagnostics, true, exit, &mut out).unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(out.ends_with('\n'));
    out.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn orders_by_file_then_place_then_code() {
    let mixed = || {
        let a = Source::new("a.dusa", "0123456789\n0123456789\n");
        let b = Source::new("b.dusa", "0123456789\n");
        vec![
            at(&b, "M1003", 0),
            at(&a, "M1012", 11),
            at(&a, "M1012", 9),
            Diagnostic::error("M8002", "without a place"),
            at(&a, "M1011", 11),
            at(&a, "M1003", 2),
        ]
    };
    let expected = [
        "without a place",
        "M1003 at 2",
        "M1012 at 9",
        "M1011 at 11",
        "M1012 at 11",
        "M1003 at 0",
    ];
    let messages: Vec<Value> = json_lines(mixed(), 1)
        .iter()
        .filter(|value| value["kind"] == "diagnostic")
        .map(|value| value["message"].clone())
        .collect();
    assert_eq!(messages, expected);
    let text = text(mixed());
    let headers: Vec<&str> = text
        .lines()
        .filter_map(|line| Some(line.strip_prefix("error[")?.split_once("]: ")?.1))
        .collect();
    assert_eq!(headers, expected);
}

#[test]
fn the_summary_is_the_last_line_of_json_only() {
    let source = Source::new("a.dusa", "0123456789\n");
    let found = || {
        vec![
            at(&source, "M1012", 3),
            Diagnostic::warning("M1014", "w").at(Span::new(&source, 1..2)),
        ]
    };
    let lines = json_lines(found(), 1);
    assert_eq!(lines.len(), 3);
    assert_eq!(
        lines[2],
        json!({"schema": 1, "kind": "summary", "errors": 1, "warnings": 1, "exit": 1})
    );
    assert!(!text(found()).contains("summary"));

    assert_eq!(text(Vec::new()), "");
    assert_eq!(
        json_lines(Vec::new(), 0),
        [json!({"schema": 1, "kind": "summary", "errors": 0, "warnings": 0, "exit": 0})]
    );
}

#[test]
fn shows_at_most_100_errors_and_100_warnings_and_counts_all() {
    let source = Source::new("a.dusa", "x".repeat(1000));
    let many = || {
        (0..250)
            .flat_map(|offset| {
                let warning = Diagnostic::warning("M1014", format!("warning at {offset}"));
                [
                    at(&source, "M1012", offset),
                    warning.at(Span::new(&source, offset..offset + 1)),
                ]
            })
            .collect::<Vec<_>>()
    };
    let lines = json_lines(many(), 1);
    assert_eq!(lines.len(), 201);
    assert_eq!(lines[200]["errors"], 250);
    assert_eq!(lines[200]["warnings"], 250);
    // The first ones in the file, not the first ones that were found.
    assert!(lines.iter().any(|line| line["message"] == "M1012 at 99"));
    assert!(!lines.iter().any(|line| line["message"] == "M1012 at 100"));

    let text = text(many());
    assert_eq!(text.matches("error[").count(), 100);
    assert_eq!(text.matches("warning[").count(), 100);
    assert!(text.ends_with("\n150 more errors and 150 more warnings are not shown.\n"));
}

#[test]
fn says_only_what_was_left_out() {
    let source = Source::new("a.dusa", "x".repeat(200));
    let errors: Vec<_> = (0..101)
        .map(|offset| at(&source, "M1012", offset))
        .collect();
    assert!(text(errors).ends_with("\n1 more error is not shown.\n"));
    let errors: Vec<_> = (0..100)
        .map(|offset| at(&source, "M1012", offset))
        .collect();
    assert!(!text(errors).contains("not shown"));
}
