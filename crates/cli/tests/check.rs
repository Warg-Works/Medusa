//! `medusa check FILE` reads one file and reports every mistake in it as text and as JSON.
//! @spec FR-1, NFR-2

mod support;

use serde_json::{Value, json};
use std::fs::{self, File};
use std::process::{Command, Output};
use support::{Folder, expect_json, expect_text, medusa, run, text};

const BROKEN: &str = "fn main():\n\tx = 1\n    y = (2\n";

fn folder_with(name: &str, content: impl AsRef<[u8]>) -> Folder {
    let folder = Folder::new();
    fs::write(folder.path().join(name), content).unwrap();
    folder
}

fn expect_silence(output: &Output) {
    let errors = text(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    assert_eq!((text(&output.stdout), errors), ("", ""));
}

fn values(output: &Output) -> Vec<Value> {
    assert_eq!(text(&output.stdout), "");
    let lines = text(&output.stderr).lines();
    lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn a_file_without_mistakes_gives_no_output() {
    let folder = folder_with("main.dusa", "fn main():\n    pass\n");
    expect_silence(&run(&folder, &["check", "main.dusa"]));
    let output = run(&folder, &["check", "--json", "main.dusa"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        values(&output),
        [json!({"schema": 1, "kind": "summary", "errors": 0, "warnings": 0, "exit": 0})]
    );
    assert_eq!(folder.names("."), ["main.dusa"]);
}

#[test]
fn every_mistake_is_reported_as_text() {
    let folder = folder_with("main.dusa", BROKEN);
    let output = run(&folder, &["check", "main.dusa"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(text(&output.stdout), "");
    let errors = text(&output.stderr);
    let first = errors
        .find("error[M1004]: ")
        .unwrap_or_else(|| panic!("{errors}"));
    let second = errors
        .find("error[M1011]: ")
        .unwrap_or_else(|| panic!("{errors}"));
    assert!(first < second, "{errors}");
    assert_eq!(errors.matches("error[").count(), 2, "{errors}");
    assert!(
        errors.contains("\n  --> main.dusa:2:1\n   |\n 2 |  x = 1\n   | ^"),
        "{errors}"
    );
    assert!(
        errors.contains("\n  --> main.dusa:3:9\n   |\n 3 |     y = (2\n   |         ^"),
        "{errors}"
    );
    assert!(!errors.contains('\u{1b}'), "{errors}");
}

#[test]
fn every_mistake_is_reported_as_json() {
    let folder = folder_with("main.dusa", BROKEN);
    for arguments in [
        ["check", "main.dusa", "--json"],
        ["check", "--json", "main.dusa"],
    ] {
        let output = run(&folder, &arguments);
        assert_eq!(output.status.code(), Some(1));
        let values = values(&output);
        assert_eq!(values.len(), 3);
        assert_eq!(values[0]["code"], "M1004");
        assert_eq!(
            values[0]["span"],
            json!({"file": "main.dusa", "start": {"line": 2, "column": 1, "offset": 11},
                   "end": {"line": 2, "column": 2, "offset": 12}})
        );
        assert_eq!(values[1]["code"], "M1011");
        assert_eq!(
            values[1]["span"]["start"],
            json!({"line": 3, "column": 9, "offset": 26})
        );
        assert_eq!(
            values[2],
            json!({"schema": 1, "kind": "summary", "errors": 2, "warnings": 0, "exit": 1})
        );
    }
}

#[test]
fn a_warning_does_not_fail() {
    let folder = folder_with("main.dusa", "$[ a ]$\n\nX = 1\n");
    let output = run(&folder, &["check", "main.dusa"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stderr).starts_with("warning[M1014]: "));
    let output = run(&folder, &["check", "main.dusa", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(values(&output)[1]["warnings"], 1);
}

#[test]
fn a_file_is_named_as_it_was_typed() {
    let folder = Folder::new();
    fs::create_dir(folder.path().join("a b")).unwrap();
    fs::write(folder.path().join("a b/c.dusa"), "X = )\n").unwrap();
    let output = run(&folder, &["check", "a b/c.dusa"]);
    assert!(text(&output.stderr).contains("--> a b/c.dusa:1:5\n"));
    let whole = folder.path().join("a b/c.dusa");
    let output = run(&folder, &["check".as_ref(), whole.as_os_str()]);
    assert!(text(&output.stderr).contains(&format!("--> {}:1:5\n", whole.display())));
}

#[test]
fn bytes_that_are_no_text_are_a_mistake_in_the_source() {
    let folder = folder_with("main.dusa", b"X = 1\nY = '\xff'\n");
    let output = run(&folder, &["check", "main.dusa"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = text(&output.stderr);
    assert!(errors.starts_with("error[M1001]: "), "{errors}");
    assert!(errors.contains("--> main.dusa:2:6\n"), "{errors}");

    // Only as much as the limit is read, so this ends at once.
    let folder = Folder::new();
    let large = File::create(folder.path().join("main.dusa")).unwrap();
    large.set_len(1 << 40).unwrap();
    expect_text(
        &run(&folder, &["check", "main.dusa"]),
        "M1002",
        1,
        &["main.dusa", "16 MiB"],
    );
}

#[test]
fn a_file_that_cannot_be_read_is_named() {
    let folder = Folder::new();
    fs::create_dir(folder.path().join("folder.dusa")).unwrap();
    for name in ["missing.dusa", "folder.dusa"] {
        for command in ["check", "fmt"] {
            expect_text(&run(&folder, &[command, name]), "M8004", 2, &[name]);
            expect_json(
                &run(&folder, &[command, name, "--json"]),
                "M8004",
                2,
                &[name],
            );
        }
    }
}

#[test]
fn a_wrong_command_line_is_named() {
    let folder = folder_with("main.dusa", "X = )\n");
    for (arguments, named) in [
        // Packages come with M9. Until then a file is needed.
        (&["check"][..], ".dusa"),
        (&["fmt"], ".dusa"),
        (&["fmt", "--check"], ".dusa"),
        (&["check", "."], ".dusa"),
        (&["check", "main.txt"], "main.txt"),
        (&["check", "main.dusa", "other.dusa"], "other.dusa"),
        (&["check", "main.dusa", "--fast"], "--fast"),
        (&["check", "--check", "main.dusa"], "--check"),
        (&["fmt", "main.dusa", "--release"], "--release"),
        // These two cannot compile source yet (D-27).
        (&["build", "main.dusa"], "--thin"),
        (&["run", "main.dusa"], "--thin"),
    ] {
        expect_text(&run(&folder, arguments), "M8002", 2, &[named]);
        let mut json = arguments.to_vec();
        json.push("--json");
        expect_json(&run(&folder, &json), "M8002", 2, &[named]);
    }
}

#[test]
fn a_message_that_cannot_be_written_does_not_change_the_result() {
    let folder = folder_with("main.dusa", "X = )\n");
    for more in [&[][..], &["--json"]] {
        let status = Command::new(medusa())
            .args(["check", "main.dusa"])
            .args(more)
            .current_dir(folder.path())
            .stderr(File::create("/dev/full").unwrap())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(1));
    }
}
