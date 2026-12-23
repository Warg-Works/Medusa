//! A message without a place in a file is written as text and as JSON.
//! @spec NFR-2

use report::{Diagnostic, Severity, summary_json};
use serde_json::{Value, json};

fn missing_library() -> Diagnostic {
    Diagnostic::error("M6003", "Cannot find lib/ld.lld")
        .with_cause("No such file or directory")
        .with_help("Install Medusa again.")
        .with_help("Or copy the file back.")
}

fn parsed(line: &str) -> Value {
    assert!(
        !line.contains(['\n', '\r']),
        "JSON Lines need one line: {line:?}"
    );
    serde_json::from_str(line).unwrap()
}

#[test]
fn an_error_keeps_what_it_was_made_from() {
    let diagnostic = missing_library();
    assert_eq!(diagnostic.code, "M6003");
    assert!(matches!(diagnostic.severity, Severity::Error));
    assert_eq!(diagnostic.message, "Cannot find lib/ld.lld");
    assert_eq!(
        diagnostic.cause.as_deref(),
        Some("No such file or directory")
    );
    assert_eq!(
        diagnostic.help,
        ["Install Medusa again.", "Or copy the file back."]
    );
}

#[test]
fn text_names_code_message_cause_and_help() {
    assert_eq!(
        missing_library().text(),
        "error[M6003]: Cannot find lib/ld.lld\n\
         \x20 cause: No such file or directory\n\
         \x20 help: Install Medusa again.\n\
         \x20 help: Or copy the file back."
    );
    assert_eq!(
        Diagnostic::error("M8002", "Unknown command fly").text(),
        "error[M8002]: Unknown command fly"
    );
}

#[test]
fn further_lines_of_a_cause_are_indented() {
    let linker = Diagnostic::error("M6004", "ld.lld failed")
        .with_cause("undefined symbol: a\nreferenced by b\n");
    assert_eq!(
        linker.text(),
        "error[M6004]: ld.lld failed\n  cause: undefined symbol: a\n    referenced by b"
    );
    assert_eq!(
        parsed(&linker.json())["cause"],
        "undefined symbol: a\nreferenced by b\n"
    );
}

#[test]
fn json_has_every_field_of_the_contract() {
    assert_eq!(
        parsed(&missing_library().json()),
        json!({
            "schema": 1, "kind": "diagnostic", "code": "M6003", "severity": "error",
            "message": "Cannot find lib/ld.lld",
            "cause": "No such file or directory",
            "span": null,
            "related": [],
            "help": [{"message": "Install Medusa again.", "edits": []},
                     {"message": "Or copy the file back.", "edits": []}]
        })
    );
    assert_eq!(
        parsed(&Diagnostic::error("M8002", "Unknown command fly").json()),
        json!({
            "schema": 1, "kind": "diagnostic", "code": "M8002", "severity": "error",
            "message": "Unknown command fly", "cause": null, "span": null,
            "related": [], "help": []
        })
    );
}

#[test]
fn json_carries_any_text() {
    let text =
        "\"quoted\" C:\\new\\table\ttab\r\nline \u{0} \u{1b}[31m \u{7f} \u{2028} é €\u{1f40d}";
    let diagnostic = Diagnostic::error("M8003", text)
        .with_cause(text)
        .with_help(text);
    let value = parsed(&diagnostic.json());
    assert_eq!(value["message"], text);
    assert_eq!(value["cause"], text);
    assert_eq!(value["help"][0]["message"], text);
}

#[test]
fn the_summary_counts_and_names_the_exit_status() {
    assert_eq!(
        parsed(&summary_json(1, 0, 134)),
        json!({"schema": 1, "kind": "summary", "errors": 1, "warnings": 0, "exit": 134})
    );
}

#[test]
fn every_code_is_listed_with_meaning_and_example() {
    let list = include_str!("../codes.toml");
    for code in [
        "M6001", "M6002", "M6003", "M6004", "M6005", "M8001", "M8002", "M8003", "M9001",
    ] {
        let header = format!("[{code}]");
        let mut sections = list.split("\n[").filter(|part| {
            part.trim_start_matches('[')
                .starts_with(&format!("{code}]"))
        });
        let section = sections
            .next()
            .unwrap_or_else(|| panic!("codes.toml has no {header}"));
        assert!(sections.next().is_none(), "{header} stands twice");
        for key in ["meaning = ", "example = "] {
            assert!(
                section.lines().any(|line| line.starts_with(key)),
                "{header} has no {key}"
            );
        }
    }
}
