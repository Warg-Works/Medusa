//! M26.3.3: an empty list that can fit nowhere names the clash of its place.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function, within, words};
use findings::related;

const HEAD: &str = "record P:\n    name: str\nrecord R:\n    x: int\n";
const PARAMS: &str = "c: bool, p: P, n: int, d: list[str]";

/// One message with this code, which never asks for an annotation.
fn message(cases: &mut Cases, source: String, code: &str) {
    cases.case(source.clone(), || {
        let value = within(&source, &[code]);
        let said = words(&value);
        assert!(!said.contains("annotation"), "{said}");
    });
}

/// The same for lines of a function that end in `«…»` around the whole of the last.
fn line(cases: &mut Cases, line: &str, code: &str) {
    let marked = format!("«{line}»");
    message(cases, format!("{HEAD}{}", function(PARAMS, &marked)), code);
}

/// A conditional result: the message of the result, or of the arms that do not agree.
fn returned(cases: &mut Cases, source: String) {
    cases.case(source.clone(), || {
        let said = words(&within(&source, &["M2026", "M2033"]));
        assert!(!said.contains("annotation"), "{said}");
    });
}

#[test]
fn a_place_that_wants_no_elements() {
    let mut cases = Cases::default();
    for (ty, other) in [("str", "\"a\""), ("bool", "True"), ("int", "1")] {
        let source = format!("fn f(c: bool) -> {ty}:\n    return «[] if c else {other}»\n");
        returned(&mut cases, source);
    }
    line(&mut cases, "x: str = [] if c else \"a\"", "M2030");
    line(&mut cases, "x: str = []", "M2030");
    line(&mut cases, "x: unit = []", "M2030");
    line(&mut cases, "x: int = []", "M2030");
    line(&mut cases, "x: R = [] if c else R(1)", "M2030");
    line(&mut cases, "p.name = []", "M2030");
    line(&mut cases, "d[0] = []", "M2030");
    line(&mut cases, "d.append([])", "M2008");
    line(&mut cases, "n += []", "M2014");
    line(&mut cases, "_ = [] if c else 1", "M2033");
    for marked in ["«[[]] if c else 1»", "«([]) if c else 1»"] {
        let source = format!("fn f(c: bool) -> int:\n    return {marked}\n");
        returned(&mut cases, source);
    }
    cases.finish();
}

#[test]
fn a_list_with_a_declared_item_type() {
    let mut cases = Cases::default();
    let head = "fn gl(a: list[int]):\n    pass\n";
    for lines in [
        "z: list[str] = [\"a\", «[]»]",
        "z: list[int] = [«[]», 1]",
        "z: list[int] = [«[1]», []]",
        "gl([«[]», 1])",
        "z: set[int] = {«[]»}",
    ] {
        message(
            &mut cases,
            format!("{head}{}", function("", lines)),
            "M2008",
        );
    }
    let source = "fn f() -> list[int]:\n    return [«[]», 1]\n".to_string();
    message(&mut cases, source, "M2008");
    cases.finish();
}

#[test]
fn a_literal_whose_items_do_not_agree() {
    let mut cases = Cases::default();
    for lines in [
        "_ = {1: «[]», 2: «1»}",
        "_ = [[[]], «[1]»]",
        "_ = [[1], «[[]]»]",
    ] {
        message(&mut cases, function("c: bool", lines), "M2008");
    }
    cases.case("[[], [[1]]]", || {
        let source = function("", "_ = [[], [[1]]]");
        assert_eq!(answer(&source).codes(), [""; 0]);
    });
    let source = function("", "_ = [‹[]›, «1»]");
    cases.case("the item and the empty list", || {
        related(&source, "M2008");
    });
    cases.finish();
}

#[test]
fn one_fault_gives_one_message() {
    let mut cases = Cases::default();
    for (lines, code) in [
        ("x = []\n_ = [x, 1]", "M2008"),
        ("_ = [[], 1, missing]", "M2002"),
        ("XS = []\nXS.append()", "M2024"),
    ] {
        let source = function("", lines);
        cases.case(lines, || {
            assert_eq!(answer(&source).codes(), [code], "{source}");
        });
    }
    // A failed operation on an open value says no more than with the type written down.
    for (ty, lines) in [
        ("int", "k = x[0] == \"a\"\nj: int = k\nx.append(1)"),
        ("str", "k = f32(x[0])\nj: int = k\nx.append(\"a\")"),
        ("str", "k = d[x[0]]\nj: str = k\nx.append(\"a\")"),
        ("str", "k = x[0]\nwhile c:\n    k = f32(k)\nx.append(\"a\")"),
    ] {
        let program = |first: &str| function("c: bool, d: list[int]", &format!("{first}\n{lines}"));
        let (open, written) = (program("x = []"), program(&format!("x: list[{ty}] = []")));
        cases.case(lines, || {
            let (open, written) = (answer(&open), answer(&written));
            assert_eq!(written.messages.len(), 1, "{:?}", written.messages);
            assert_eq!(open.codes(), written.codes(), "{:?}", open.messages);
        });
    }
    cases.finish();
}

#[test]
fn the_message_names_the_item_that_does_not_agree() {
    let mut cases = Cases::default();
    let source = function("", "_ = [[[]], [], «[1]»]");
    cases.case("the third item", || {
        within(&source, &["M2008"]);
    });
    let source = function("", "x = []\n_ = [x, «1»]\nx.append(1)");
    cases.case("the type that is known at the end", || {
        let value = within(&source, &["M2008"]);
        let said = words(&value);
        assert!(said.contains("list[i64]"), "{said}");
        assert!(!said.contains("list[?]"), "{said}");
    });
    cases.finish();
}
