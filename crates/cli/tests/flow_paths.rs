//! Which paths go on and which types they carry follow what can really run.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::{at, related};
use semantics::{accepts, rejects};
use std::process::Command;
use support::{Folder, medusa, text};

/// A function with a result around these statements. It is accepted only if
/// they never complete.
fn ends(statements: &str) -> String {
    let mut source = String::from("fn g(n: int):\n    pass\nfn «f»(flag: bool) -> ‹int›:\n");
    for line in statements.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn an_expression_that_never_completes_ends_the_path_wherever_it_stands() {
    for statements in [
        "panic(\"a\")",
        "assert(False)",
        "x = panic(\"a\")",
        "x: int = panic(\"a\")",
        "x: str = panic(\"a\")",
        "x: list[int] = panic(\"a\")",
        "_ = panic(\"a\")",
        "g(panic(\"a\"))",
        "print(panic(\"a\"))",
        "x = 1 + panic(\"a\")",
        "x = panic(\"a\") + 1",
        "x = -panic(\"a\")",
        "x = [1, panic(\"a\")]",
        "if panic(\"a\"):\n    pass",
        "while panic(\"a\"):\n    pass",
        "x = 1 if panic(\"a\") else 2",
        "x = panic(\"a\") if flag else panic(\"b\")",
        "return panic(\"a\")",
        "loop:\n    break panic(\"a\")",
    ] {
        accepts(&ends(statements).replace(['«', '»', '‹', '›'], ""));
    }
}

#[test]
fn what_never_completes_conflicts_with_nothing() {
    accepts("fn f(x: bool) -> int = 1 if x else panic(\"a\")\n");
    accepts("fn f(x: bool) -> int = panic(\"a\") if x else 1\n");
    accepts("fn f(x: bool):\n    y = 1 if x else panic(\"a\")\n    z: int = y\n");
    accepts("fn f():\n    if panic(\"a\"):\n        pass\n");
}

#[test]
fn the_path_goes_on_when_only_a_part_that_may_be_skipped_never_completes() {
    for statements in [
        "x = flag and panic(\"a\")",
        "x = flag or panic(\"a\")",
        "x = False and panic(\"a\")",
        "x = 1 if flag else panic(\"a\")",
        "if flag:\n    panic(\"a\")",
    ] {
        related(&ends(statements), "M2026");
    }
}

#[test]
fn types_change_inside_code_that_does_not_run_and_nowhere_else() {
    accepts(
        "fn f():\n    x = 1\n    if False:\n        x = f32(x)\n        y = x + 0.5\n    z: int = x\n",
    );
    accepts("fn f():\n    x = 1\n    return\n    x = f32(x)\n    y = x + 0.5\n");
    accepts(
        "fn f(flag: bool):\n    x = 1\n    if flag:\n        return\n        x = f32(x)\n        y = x + 0.5\n    z: int = x\n",
    );
    rejects(
        "fn g(‹n›: int):\n    pass\nfn f():\n    x = 1\n    if False:\n        x = f32(x)\n        g(«x»)\n",
        "M2025",
        &["f32"],
    );
}

#[test]
fn a_failed_conversion_leaves_the_target_type() {
    at(
        "fn g(a: u8):\n    pass\nfn f():\n    x = 1\n    x = «u8»(300)\n    g(x)\n",
        &["M2013"],
    );
    at(
        "fn f():\n    x = 1\n    x = f32(«missing»)\n    y = x + 0.5\n",
        &["M2002"],
    );
}

#[test]
fn loops_and_terminating_calls_count_as_the_paths_they_are() {
    related(
        "fn «f»(xs: list[int]) -> ‹int›:\n    for x in xs:\n        return x\n",
        "M2026",
    );
    accepts("fn f() -> int:\n    panic(\"a\")\n");
    accepts("fn f() -> int:\n    assert(False)\n");
    for end in ["panic(\"a\")", "assert(False)"] {
        accepts(&format!(
            "fn f(flag: bool):\n    x = 1\n    if flag:\n        x = f32(x)\n        {end}\n    y: int = x\n"
        ));
    }
    rejects(
        "fn f(flag: bool):\n    value = «loop»:\n        if flag:\n            break ‹1›\n        ‹break›\n",
        "M2031",
        &[],
    );
    // The reason for this round: a discarded panic ends the path.
    accepts("fn f() -> int:\n    _ = panic(\"stop\")\n");
}

/// Runs check with no more than this many KiB of address space.
fn within(folder: &Folder, kib: u64) -> std::process::Output {
    Command::new("sh")
        .args(["-c", "ulimit -v \"$1\" && exec \"$0\" check main.dusa"])
        .arg(medusa())
        .arg(kib.to_string())
        .current_dir(folder.path())
        .output()
        .unwrap()
}

#[test]
fn memory_grows_with_the_bindings_and_not_with_bindings_times_edges() {
    let empty = Folder::new();
    std::fs::write(empty.path().join("main.dusa"), "").unwrap();
    // The least address space in which an empty file can be checked, to 1 MiB.
    let (mut low, mut high) = (0, 4 << 20);
    assert!(within(&empty, high).status.success());
    while high - low > 1024 {
        let middle = (low + high) / 2;
        if within(&empty, middle).status.success() {
            high = middle;
        } else {
            low = middle;
        }
    }

    let mut source = String::from("fn f(flag: bool):\n");
    for index in 0..2000 {
        source.push_str(&format!("    x{index} = 1\n"));
    }
    source.push_str("    while flag:\n");
    for index in 0..2000 {
        source.push_str(&format!(
            "        x{index} = f32(x{index})\n        x{index} = int(x{index}, mode=round)\n"
        ));
    }
    for _ in 0..2000 {
        source.push_str("        if flag:\n            continue\n");
    }
    let folder = Folder::new();
    std::fs::write(folder.path().join("main.dusa"), source).unwrap();
    let output = within(&folder, high + 300 * 1024);
    assert!(
        output.status.success(),
        "{:?} with {} KiB for an empty file: {}",
        output.status,
        high,
        text(&output.stderr)
            .lines()
            .take(5)
            .collect::<Vec<_>>()
            .join("\n")
    );
}
