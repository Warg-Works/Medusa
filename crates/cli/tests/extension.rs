//! Source files end in `.dusa`, and no other extension is read (D-32).
//! @spec FR-1, NFR-2

mod support;

use std::fs;
use support::{Folder, expect_json, expect_text, run, text};

const SOURCE: &str = "X=1\n";
const COMMANDS: [&[&str]; 3] = [&["check"], &["fmt"], &["fmt", "--check"]];

fn with<'a>(command: &[&'a str], more: &[&'a str]) -> Vec<&'a str> {
    [command, more].concat()
}

#[test]
fn check_and_fmt_read_a_dusa_file() {
    let folder = Folder::new();
    let file = folder.path().join("main.dusa");
    fs::write(&file, SOURCE).unwrap();
    let silent = |arguments: &[&str]| {
        let output = run(&folder, arguments);
        let written = (text(&output.stdout), text(&output.stderr));
        assert_eq!(written, ("", ""), "{arguments:?}");
        assert_eq!(output.status.code(), Some(0), "{arguments:?}");
    };
    silent(&["check", "main.dusa"]);
    let output = run(&folder, &["fmt", "--check", "main.dusa"]);
    let errors = text(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{errors}");
    for part in [
        "error[M1019]: ",
        "\n  --> main.dusa:1:1\n",
        "medusa fmt main.dusa",
    ] {
        assert!(errors.contains(part), "no {part:?} in {errors}");
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), SOURCE);
    silent(&["fmt", "main.dusa"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "X = 1\n");
    silent(&["fmt", "--check", "main.dusa"]);
    assert_eq!(folder.names("."), ["main.dusa"]);
}

/// The content does not matter: a file with mistakes gives the same single error.
#[test]
fn another_extension_is_refused_before_the_file_is_read() {
    for name in [
        "main.med",
        "main.dusa.med",
        "main.DUSA",
        "main.dusa2",
        "main",
    ] {
        for content in [SOURCE, "X = )\n"] {
            let folder = Folder::new();
            fs::write(folder.path().join(name), content).unwrap();
            for command in COMMANDS {
                let found = format!("found {name:?}");
                let named = ["Expected a .dusa source file", &found];
                let output = run(&folder, &with(command, &[name]));
                expect_text(&output, "M8002", 2, &named);
                let output = run(&folder, &with(command, &[name, "--json"]));
                expect_json(&output, "M8002", 2, &named);
            }
            assert_eq!(folder.names("."), [name]);
            assert_eq!(
                fs::read_to_string(folder.path().join(name)).unwrap(),
                content
            );
        }
    }
}

#[test]
fn a_missing_argument_names_the_extension() {
    let folder = Folder::new();
    for command in COMMANDS {
        let named = ["Expected one .dusa source file"];
        expect_text(&run(&folder, command), "M8002", 2, &named);
        expect_json(
            &run(&folder, &with(command, &["--json"])),
            "M8002",
            2,
            &named,
        );
    }
}

/// Source cannot be compiled yet (D-27). Only the name of a source file gets that answer.
#[test]
fn build_and_run_know_a_dusa_file() {
    let folder = Folder::new();
    for command in ["build", "run"] {
        let output = run(&folder, &[command, "main.dusa"]);
        expect_text(
            &output,
            "M8002",
            2,
            &["cannot compile source yet", "--thin"],
        );
        let output = run(&folder, &[command, "main.med"]);
        expect_text(&output, "M8002", 2, &["Invalid argument \"main.med\""]);
    }
}

#[test]
fn a_trap_of_the_fixed_program_names_its_dusa_file() {
    let output = run(&Folder::new(), &["run", "--thin", "3"]);
    let errors = text(&output.stderr);
    assert!(errors.contains("\n  --> thin.dusa:2:12\n"), "{errors}");
}
