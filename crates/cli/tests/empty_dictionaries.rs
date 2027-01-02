//! M4.1.2: an empty dictionary in a place with a type has that type.
//! @spec FR-3, NFR-2
mod semantics;
mod support;

use report::Source;
use semantics::{FILE, rejects};

const DECLARED: &str = "fn use_it(d: dict[str, int]):\n    pass\nfn gi(a: int) -> int = a\n";

fn checked(source: &str) -> check::Checked {
    let file = Source::new(FILE, source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    check::check(&file, &parsed)
}

/// No message and nothing left to a later module.
fn fine(source: &str) -> check::Checked {
    let found = checked(source);
    let messages: Vec<_> = found
        .diagnostics
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    assert!(messages.is_empty(), "{messages:?} in\n{source}");
    assert!(
        found.undecided().is_empty(),
        "{:?} in\n{source}",
        found.undecided()
    );
    found
}

/// `f` with these lines, behind the declarations that they use.
fn function(lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f():\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The type of each `{}` at its own place, in the order of the source.
fn literals_are(lines: &str, types: &[&str]) {
    let source = function(lines);
    let found = fine(&source);
    let places: Vec<_> = source.match_indices("{}").map(|(at, _)| at).collect();
    assert_eq!(places.len(), types.len(), "{source}");
    for (at, ty) in places.into_iter().zip(types) {
        assert!(
            found
                .operations()
                .iter()
                .any(|o| { o.range.start as usize == at && o.ty.as_deref() == Some(*ty) }),
            "no {ty} at the literal at {at}: {:?}\n{source}",
            found.operations()
        );
    }
}

#[test]
fn a_written_place_gives_the_dictionary_its_type() {
    let source = function(
        "counts: dict[str, int] = {}\nfor w in [\"a\", \"b\"]:\n    if w in counts:\n        counts[w.copy()] += 1\n    else:\n        counts[w.copy()] = 1\nfor key in counts:\n    _ = key.upper()\n_ = len(counts)",
    );
    let found = fine(&source);
    let type_at =
        |before: &str| found.type_at((source.find(before).unwrap() + before.len()) as u32);
    assert_eq!(
        type_at("    counts: dict[str, int] = {}\n    for w in [\"a\", \"b\"]:\n        if w in "),
        Some("dict[str, i64]"),
        "{source}"
    );
    assert_eq!(type_at("    for "), Some("str"), "{source}");
    assert_eq!(
        type_at("    for key in counts:\n        _ = "),
        Some("str"),
        "{source}"
    );
}

#[test]
fn an_argument_a_result_and_an_item_give_it_their_type() {
    let inner = "dict[str, i64]";
    for (lines, types) in [
        ("use_it({})", &[inner][..]),
        ("use_it(d={})", &[inner]),
        (
            "xs: list[dict[str, int]] = [{}, {}]\nxs.append({})\nxs[0] = {}\n_ = xs[0][\"a\"] + 1",
            &[inner; 4],
        ),
        ("t: tuple[int, dict[str, int]] = (1, {})\n_ = t", &[inner]),
        (
            "n: dict[str, dict[str, int]] = {}\nn[\"a\"] = {}\nn[\"a\"][\"b\"] = 1",
            &["dict[str, dict[str, i64]]", inner],
        ),
        (
            "c: dict[str, int] = {}\nc[\"a\"] = 1\nc = {}\n_ = c",
            &[inner; 2],
        ),
        (
            "c: bool = True\nd: dict[str, int] = {} if c else {\"a\": 1}\n_ = d",
            &[inner],
        ),
        ("c: dict[str, int] = ({})\n_ = c", &[inner]),
    ] {
        literals_are(lines, types);
    }
    fine("fn f() -> dict[str, int]:\n    return {}\n");
    fine("fn f() -> dict[str, int] = {}\n");
    fine("fn f(write d: dict[int, str]):\n    d = {}\n");
}

/// Code, words, line and marked text of each message.
fn said(source: &str) -> Vec<(&'static str, String, usize, String)> {
    checked(source)
        .diagnostics
        .iter()
        .map(|d| {
            let span = d.span.as_ref().unwrap();
            let line = source[..span.start as usize].matches('\n').count();
            let marked = source[span.start as usize..span.end as usize].to_owned();
            (d.code, d.message.clone(), line, marked)
        })
        .collect()
}

#[test]
fn what_follows_is_checked_with_the_type() {
    // A local from `{}` answers as a parameter of the same type does.
    for line in [
        "c[1] = 1",
        "c[\"a\"] = \"b\"",
        "x: str = c[\"a\"]",
        "c[\"a\"] += \"b\"",
        "_ = 1 in c",
        "for k in c:\n        _ = k + 1",
        "c[\"a\"].append(1)",
    ] {
        let local = format!("fn f():\n    c: dict[str, int] = {{}}\n    {line}\n");
        let written = format!("fn f(write c: dict[str, int]):\n    pass\n    {line}\n");
        let expected = said(&written);
        assert_eq!(expected.len(), 1, "{written}\n{expected:?}");
        assert_eq!(said(&local), expected, "{local}");
    }
}

#[test]
fn a_place_that_is_no_dictionary_refuses_it() {
    for (before, after) in [
        ("x: int = ", ""),
        ("x: str = ", ""),
        ("x: list[int] = ", ""),
        ("x: set[int] = ", ""),
        ("_ = gi(", ")"),
    ] {
        // The message stands at the target of an assignment and at an argument.
        let messages = |literal: &str| {
            let source = function(&format!("{before}{literal}{after}"));
            checked(&source)
                .diagnostics
                .iter()
                .map(|d| (d.code, d.span.as_ref().unwrap().start))
                .collect::<Vec<_>>()
        };
        let expected = messages("{1: 2}");
        assert_eq!(expected.len(), 1, "{before}");
        assert_eq!(messages("{}"), expected, "{before}");
    }
}

#[test]
fn a_dictionary_without_a_type_waits_for_collections() {
    for source in [
        "fn f():\n    d = {}\n",
        "fn f():\n    _ = {}\n",
        "fn f():\n    d = {}\n    d[\"a\"] = 1\n",
    ] {
        let found = checked(source);
        assert!(found.diagnostics.is_empty(), "{source}");
        assert!(
            found.undecided().iter().any(|place| place.module == "M11"),
            "{:?} in\n{source}",
            found.undecided()
        );
    }
}

#[test]
fn a_refused_dictionary_is_the_same_in_text_and_json() {
    rejects(
        "fn gi(‹a›: int) -> int = a\nfn f():\n    _ = gi(«{}»)\n",
        "M2025",
        &["a"],
    );
}
