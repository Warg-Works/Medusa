//! The runner finds out whether Medusa does what a case asks for, and says what differs.
//! @spec NFR-2, FR-1

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Two messages as `medusa --json` writes them.
const MESSAGES: &str = r#"{"schema": 1, "kind": "diagnostic", "code": "M1004", "severity": "error", "message": "A tab", "cause": null, "span": {"file": "main.dusa", "start": {"line": 2, "column": 1, "offset": 11}, "end": {"line": 2, "column": 2, "offset": 12}}, "related": [], "help": []}
{"schema": 1, "kind": "diagnostic", "code": "M3102", "severity": "error", "message": "Cannot replace", "cause": null, "span": {"file": "main.dusa", "start": {"line": 4, "column": 5, "offset": 58}, "end": {"line": 4, "column": 19, "offset": 72}}, "related": [{"label": "loan begins", "span": {"file": "main.dusa", "start": {"line": 3, "column": 11, "offset": 38}, "end": {"line": 3, "column": 26, "offset": 53}}}], "help": []}
{"schema": 1, "kind": "summary", "errors": 2, "warnings": 0, "exit": 1}
"#;

/// A folder with cases, removed again when the test passes.
struct Cases(PathBuf);

impl Cases {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "cases-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// Adds a case with this end of its `case.toml`, and the messages in a file.
    fn add(&self, id: &str, rest: &str) {
        let head = format!("id = \"{id}\"\nrequirement = \"FR-1\"\ngate = 1\nlevel = \"\"\n");
        self.add_whole(id, &(head + rest));
    }

    fn add_whole(&self, id: &str, toml: &str) {
        let folder = self.0.join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("case.toml"), toml).unwrap();
        fs::write(folder.join("messages"), MESSAGES).unwrap();
    }

    /// Runs the cases with a shell in the place of Medusa: `command` is what sh gets.
    fn run(&self, ids: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_conformance"))
            .args(["--medusa", "/bin/sh", "--timeout", "2", "--cases"])
            .arg(&self.0)
            .args(ids)
            .output()
            .unwrap()
    }

    /// Runs one case that has to fail, and gives back what was said about it.
    fn fails(rest: &str) -> String {
        let cases = Self::new();
        cases.add("SYN01", rest);
        let output = cases.run(&["SYN01"]);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(1), "{rest}\ngave\n{said}");
        assert!(said.starts_with("SYN01 failed\n"), "{said}");
        said
    }

    fn passes(rest: &str) {
        let cases = Self::new();
        cases.add("SYN01", rest);
        let output = cases.run(&["SYN01"]);
        let said = said(&output);
        assert_eq!(output.status.code(), Some(0), "{rest}\ngave\n{said}");
        assert_eq!(said, "SYN01 passed\n1 passed, 0 failed, 0 skipped\n");
    }
}

impl Drop for Cases {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn said(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn compares_exit_status_and_output() {
    Cases::passes("[[run]]\ncommand = [\"-c\", \"echo a; exit 3\"]\nexit = 3\nstdout = \"a\\n\"\n");
    // The status is 0 unless the case names another.
    Cases::passes("[[run]]\ncommand = [\"-c\", \"true\"]\n");
    let said = Cases::fails("[[run]]\ncommand = [\"-c\", \"exit 3\"]\n");
    assert!(
        said.contains("exit") && said.contains('0') && said.contains('3'),
        "{said}"
    );
    let said = Cases::fails("[[run]]\ncommand = [\"-c\", \"echo abc\"]\nstdout = \"abd\\n\"\n");
    assert!(said.contains("abc") && said.contains("abd"), "{said}");
    // What medusa said on standard error helps to find the reason.
    let said = Cases::fails("[[run]]\ncommand = [\"-c\", \"echo why >&2; exit 1\"]\n");
    assert!(said.contains("why"), "{said}");
    // A program that a signal ended has 128 and its number, as in a shell.
    Cases::passes("[[run]]\ncommand = [\"-c\", \"kill -ABRT $$\"]\nexit = 134\n");
}

#[test]
fn compares_codes_places_and_related_places() {
    // The shell gets --json as its argument 0, and only then writes the messages.
    let run = |expected: &str| {
        format!(
            "[[run]]\ncommand = [\"-c\", 'test \"$0\" = --json && cat messages >&2; exit 1']\nexit = 1\n{expected}"
        )
    };
    let codes = "codes = [\"M1004\", \"M3102\"]\n";
    let at = "at = [\"main.dusa:2:1\", \"main.dusa:4:5\"]\n";
    let related = "related = [[], [\"main.dusa:3:11\"]]\n";
    Cases::passes(&run(&format!("{codes}{at}{related}")));
    Cases::passes(&run(at));
    for (wrong, named) in [
        ("codes = [\"M1004\"]\n", "M3102"),
        ("codes = []\n", "M1004"),
        ("codes = [\"M3102\", \"M1004\"]\n", "M3102"),
        (
            "at = [\"main.dusa:2:1\", \"main.dusa:4:6\"]\n",
            "main.dusa:4:5",
        ),
        ("related = [[], []]\n", "main.dusa:3:11"),
        ("related = [[]]\n", "main.dusa:3:11"),
    ] {
        let said = Cases::fails(&run(wrong));
        assert!(said.contains(named), "{wrong} gave {said}");
    }
    // Output that is no JSON cannot confirm that there are no codes.
    Cases::fails("[[run]]\ncommand = [\"-c\", \"echo oops >&2\"]\ncodes = []\n");
    Cases::fails("[[run]]\ncommand = [\"-c\", \"true\"]\ncodes = []\n");
}

#[test]
fn looks_for_texts_in_their_order() {
    let run = |texts: &str| {
        format!("[[run]]\ncommand = [\"-c\", \"echo one two three >&2\"]\nstderr = [{texts}]\n")
    };
    Cases::passes(&run("\"one\", \"three\""));
    assert!(Cases::fails(&run("\"three\", \"one\"")).contains("one"));
    assert!(Cases::fails(&run("\"one\", \"one\"")).contains("one"));
    assert!(Cases::fails(&run("\"four\"")).contains("four"));
}

#[test]
fn gives_a_run_its_surroundings() {
    Cases::passes(
        "[[run]]\ncommand = [\"-c\", 'cat; echo \"$WHO\"']\nstdin = \"a\\n\"\nenv = { WHO = \"b\" }\nstdout = \"a\\nb\\n\"\n",
    );
    // The faults of the test build are planted for this run only.
    Cases::passes(
        "[[run]]\ncommand = [\"-c\", 'echo \"$MEDUSA_TEST_FAULT\"']\nfault = \"drop-guard:pick#0/g0\"\nstdout = \"drop-guard:pick#0/g0\\n\"\n\n[[run]]\ncommand = [\"-c\", 'echo \"$MEDUSA_TEST_FAULT\"']\nstdout = \"\\n\"\n",
    );
}

#[test]
fn compares_files_and_keeps_the_case_as_it_is() {
    let cases = Cases::new();
    cases.add(
        "SYN01",
        "[[run]]\ncommand = [\"-c\", \"cat a.dusa > b.dusa; rm messages\"]\nwrite = { \"a.dusa\" = \"one\", \"new/c.dusa\" = \"\" }\nfiles = { \"b.dusa\" = \"one\", \"a.dusa\" = \"*\", \"new/c.dusa\" = \"\" }\nabsent = [\"messages\"]\n\n[[run]]\ncommand = [\"-c\", \"cat b.dusa\"]\nstdout = \"one\"\n",
    );
    for _ in 0..2 {
        let output = cases.run(&["SYN01"]);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    }
    let mut names: Vec<_> = fs::read_dir(cases.0.join("SYN01"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["case.toml", "messages"]);

    for (expected, named) in [
        ("files = { \"messages\" = \"x\" }", "messages"),
        ("files = { \"none.dusa\" = \"*\" }", "none.dusa"),
        ("absent = [\"messages\"]", "messages"),
    ] {
        let said = Cases::fails(&format!(
            "[[run]]\ncommand = [\"-c\", \"true\"]\n{expected}\n"
        ));
        assert!(said.contains(named), "{said}");
    }
}

#[test]
fn the_second_run_is_named_when_it_fails() {
    let said = Cases::fails(
        "[[run]]\ncommand = [\"-c\", \"true\"]\n\n[[run]]\ncommand = [\"-c\", \"exit 7\"]\n",
    );
    assert!(said.contains("run 2"), "{said}");
    assert!(!said.contains("run 1"), "{said}");
}

#[test]
fn a_run_that_does_not_end_fails() {
    let start = Instant::now();
    let said = Cases::fails("[[run]]\ncommand = [\"-c\", \"sleep 60\"]\n");
    assert!(said.contains("2 s"), "{said}");
    assert!(start.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_run_for_another_machine_is_skipped_openly() {
    let cases = Cases::new();
    cases.add("SYN01", "[[run]]\ncommand = [\"-c\", \"true\"]\n");
    cases.add(
        "SYN02",
        "[[run]]\nmachine = \"windows-vm\"\ncommand = [\"-c\", \"exit 1\"]\n",
    );
    let output = cases.run(&[]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        said(&output),
        "SYN01 passed\nSYN02 skipped: needs windows-vm\n1 passed, 0 failed, 1 skipped\n"
    );
}

#[test]
fn without_a_name_all_cases_run_in_order() {
    let cases = Cases::new();
    cases.add("TYP01", "[[run]]\ncommand = [\"-c\", \"true\"]\n");
    cases.add("SYN02", "[[run]]\ncommand = [\"-c\", \"exit 1\"]\n");
    cases.add("SYN01", "[[run]]\ncommand = [\"-c\", \"true\"]\n");
    let output = cases.run(&[]);
    assert_eq!(output.status.code(), Some(1));
    let said = said(&output);
    let heads: Vec<&str> = said.lines().filter(|line| !line.starts_with(' ')).collect();
    assert_eq!(
        heads,
        [
            "SYN01 passed",
            "SYN02 failed",
            "TYP01 passed",
            "2 passed, 1 failed, 0 skipped"
        ]
    );
    let output = cases.run(&["TYP01"]);
    assert_eq!(output.status.code(), Some(0));
}

/// A case that asks for nothing, or for something misspelled, would always pass.
#[test]
fn a_case_that_is_written_wrong_is_no_success() {
    let run = "[[run]]\ncommand = [\"-c\", \"true\"]\n";
    let head = "requirement = \"FR-1\"\ngate = 1\nlevel = \"\"\n";
    for (toml, named) in [
        (format!("id = \"SYN09\"\n{head}{run}"), "SYN09"),
        (format!("id = \"SYN01\"\n{head}"), "run"),
        (
            format!("id = \"SYN01\"\n{head}{run}code = [\"M1004\"]\n"),
            "code",
        ),
        (format!("id = \"SYN01\"\n{head}extra = 1\n{run}"), "extra"),
        (
            format!("id = \"SYN01\"\n{head}test = \"cli::abi01\"\n{run}"),
            "test",
        ),
        (
            format!("id = \"SYN01\"\n{head}[[run]]\ncommand = []\n"),
            "command",
        ),
        (
            format!("id = \"SYN01\"\n{head}{run}write = {{ \"../a\" = \"\" }}\n"),
            "../a",
        ),
        (
            format!("id = \"SYN01\"\n{head}{run}files = {{ \"/etc/passwd\" = \"*\" }}\n"),
            "/etc/passwd",
        ),
        (
            format!("id = \"SYN01\"\n{head}{run}machine = \"mars\"\n"),
            "mars",
        ),
        ("id = ".to_string(), "case.toml"),
    ] {
        let cases = Cases::new();
        cases.add_whole("SYN01", &toml);
        let output = cases.run(&["SYN01"]);
        let errors = String::from_utf8(output.stderr.clone()).unwrap();
        assert_eq!(
            output.status.code(),
            Some(2),
            "{toml}\ngave\n{}{errors}",
            said(&output)
        );
        assert!(
            errors.contains("SYN01") && errors.contains(named),
            "{errors}"
        );
    }
}

#[test]
fn an_unknown_case_is_named() {
    let cases = Cases::new();
    cases.add("SYN01", "[[run]]\ncommand = [\"-c\", \"true\"]\n");
    for ids in [&["SYN77"][..], &["SYN01", "SYN77"], &["../SYN01"]] {
        let output = cases.run(ids);
        assert_eq!(output.status.code(), Some(2), "{ids:?}");
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(errors.contains(ids.last().unwrap()), "{errors}");
    }
    // No case at all is a mistake as well.
    assert_eq!(Cases::new().run(&[]).status.code(), Some(2));
}

/// A case that is a Rust test runs through the given command, which gets crate and name.
#[test]
fn a_case_can_be_a_rust_test() {
    let cases = Cases::new();
    cases.add("ABI01", "test = \"cli::abi01\"\n");
    let run = |script: &str| {
        Command::new(env!("CARGO_BIN_EXE_conformance"))
            .args(["--medusa", "/bin/sh", "--cases"])
            .arg(&cases.0)
            .args(["--test-command", "/bin/sh", "--test-command", "-c"])
            .args(["--test-command", script, "ABI01"])
            .output()
            .unwrap()
    };
    let output = run("test \"$0 $1\" = 'cli abi01'");
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(said(&output).starts_with("ABI01 passed\n"));
    let output = run("echo reason; exit 1");
    assert_eq!(output.status.code(), Some(1));
    assert!(said(&output).starts_with("ABI01 failed\n"));
    assert!(said(&output).contains("reason"));
}
