//! M26.10.1: a nested list takes memory for each level once, not for its whole spelling.
//! @spec FR-3, NFR-2
mod support;
use std::process::{Command, Output};
use support::{Folder, diagnostics, medusa, text};

const LEVELS: usize = 10_000;

/// 192 MiB of address space, in kilobytes as the shell counts it. Written out once for each
/// level, the types of the nested chain alone take more than 280 MiB.
const BUDGET: &str = "196608";

/// A chain of lists around an empty one, which `x0.append(1)` settles after all are made.
/// With `nested` each list holds the one before, and without it each holds the first.
fn chain(nested: bool, end: &str) -> String {
    let mut source = String::from("fn f():\n    x0 = []\n");
    for level in 1..=LEVELS {
        let below = if nested { level - 1 } else { 0 };
        source.push_str(&format!("    x{level} = [x{below}]\n"));
    }
    source.push_str("    x0.append(1)\n");
    for line in end.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// Runs `medusa check` in a Linux process that cannot map more than the budget.
fn bounded(source: &str, arguments: &[&str]) -> Output {
    let folder = Folder::new();
    std::fs::write(folder.path().join("main.dusa"), source).unwrap();
    Command::new("sh")
        .args([
            "-c",
            "ulimit -v \"$1\" && shift && exec timeout 120 \"$0\" check \"$@\"",
        ])
        .arg(medusa())
        .arg(BUDGET)
        // This is about types: ownership has tests of its own.
        .env("MEDUSA_TEST_STAGE", "types")
        .arg("main.dusa")
        .args(arguments)
        .current_dir(folder.path())
        .output()
        .unwrap()
}

fn accepted(source: &str, what: &str) {
    let output = bounded(source, &[]);
    let start: String = text(&output.stderr).chars().take(400).collect();
    assert_eq!(output.status.code(), Some(0), "{what}: {start}");
}

#[test]
fn ten_thousand_nested_lists_fit_a_fixed_memory_budget() {
    // The same number of lines and lists fits when there is nothing to nest.
    accepted(
        &chain(false, "n: int = x0[0]\ndeep: int = x3[0][0]\n_ = x10000[0]"),
        "lists side by side",
    );
    // The reads at the end are typed by what stands in the innermost list.
    accepted(
        &chain(
            true,
            "n: int = x0[0]\ndeep: int = x3[0][0][0][0]\n_ = x10000[0]",
        ),
        "lists in each other",
    );
}

#[test]
fn the_outermost_list_still_knows_what_it_holds_within_the_budget() {
    // A list that was given up as unknown would fit an `int`.
    let source = chain(true, "wrong: int = x10000[0]");
    let output = bounded(&source, &["--json"]);
    let errors = text(&output.stderr);
    let start: String = errors.chars().take(400).collect();
    assert_eq!(output.status.code(), Some(1), "{start}");
    let found = diagnostics(errors, 1);
    assert_eq!(found.len(), 1, "{start}");
    assert_eq!(found[0]["code"], "M2030", "{start}");
    let line = source.lines().count();
    assert_eq!(found[0]["span"]["start"]["line"], line, "{start}");
}
