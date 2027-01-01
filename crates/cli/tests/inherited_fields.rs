//! M26.5.5: a record knows the fields that it inherits.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, left_to, within, words};
use std::process::Command;
use support::{Folder, medusa, text};

const BASES: &str = "record P:\n    a: int\nrecord E inherit P:\n    b: str\nrecord G inherit E:\n    c: bool\nfn g(p: P):\n    pass\nfn h(e: E):\n    pass\n";

#[test]
fn a_field_of_a_base_has_the_type_of_the_base() {
    let mut cases = Cases::default();
    for (head, params) in [
        (BASES.to_owned(), "x: G"),
        (BASES.to_owned(), "x: E"),
        // The derived record stands before its bases.
        (
            "record G inherit E:\n    c: bool\nrecord E inherit P:\n    b: str\nrecord P:\n    a: int\n".to_owned(),
            "x: G",
        ),
        // Two bases.
        (
            "record P:\n    a: int\nrecord Q:\n    d: str\nrecord E inherit P, Q:\n    b: bool\n".to_owned(),
            "x: E",
        ),
    ] {
        let source = format!("{head}{}", function(params, "n: int = x.a\n«s»: str = x.a"));
        cases.case(&source, || {
            within(&source, &["M2030"]);
        });
    }
    let source = format!("{BASES}{}", function("x: G", "s: str = x.b\nb: bool = x.c"));
    cases.case(&source, || {
        assert_eq!(answer(&source).codes(), [""; 0], "{source}");
    });
    cases.finish();
}

#[test]
fn a_selection_a_renaming_or_two_equal_names_are_left_to_aggregates() {
    let mut cases = Cases::default();
    for source in [
        "record P:\n    a: int\n    d: int\nrecord E inherit P:\n    include P.a\n    b: int\nfn f(e: E):\n    _ = e.a\n",
        "record P:\n    a: int\nrecord E inherit P:\n    rename P.a as z\nfn f(e: E):\n    _ = e.z\n",
        "record P:\n    a: int\nrecord Q:\n    a: str\nrecord E inherit P, Q:\n    b: int\nfn f(e: E):\n    _ = e.a\n",
    ] {
        cases.case(source, || left_to(source, "M6"));
    }
    cases.finish();
}

#[test]
fn a_record_for_its_base_is_left_to_aggregates_and_not_the_other_way() {
    let mut cases = Cases::default();
    for (params, lines) in [
        ("e: E", "g(e)"),
        ("x: G", "g(x)"),
        ("e: E", "p: P = e"),
        ("x: G", "p: P = x"),
        ("x: G", "h(x)"),
    ] {
        let source = format!("{BASES}{}", function(params, lines));
        cases.case(lines, || left_to(&source, "M6"));
    }
    for (params, marked, code) in [("p: P", "h(«p»)", "M2025"), ("p: P", "«e»: E = p", "M2030")]
    {
        let source = format!("{BASES}{}", function(params, marked));
        cases.case(marked, || {
            within(&source, &[code]);
        });
    }
    cases.finish();
}

#[test]
fn an_unknown_field_is_refused_and_names_the_record() {
    let source = format!("{BASES}{}", function("e: E", "_ = e.«zz»"));
    let value = within(&source, &["M2009"]);
    assert!(words(&value).contains("E"), "{}", words(&value));
}

#[test]
fn a_cycle_of_bases_ends() {
    let folder = Folder::new();
    let source = "record A inherit B:\n    a: int\nrecord B inherit A:\n    b: int\nrecord C inherit C:\n    c: int\nfn f(x: A, y: C):\n    _ = x.b\n    _ = x.a\n    _ = y.c\n";
    std::fs::write(folder.path().join("main.dusa"), source).unwrap();
    let output = Command::new("timeout")
        .arg("60")
        .arg(medusa())
        .args(["check", "main.dusa"])
        .current_dir(folder.path())
        .output()
        .unwrap();
    let status = output.status.code();
    assert!(
        matches!(status, Some(0 | 1)),
        "{status:?} {}",
        text(&output.stderr)
    );
}
