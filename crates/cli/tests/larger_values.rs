//! M26.14.1: an assignment and a choice settle lists inside larger values.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function};
use findings::report;

const PARAMS: &str = "c: bool, n: int";

/// No message and no place left open.
fn settled(cases: &mut Cases, lines: &str) {
    let source = function(PARAMS, lines);
    cases.case(lines, || {
        let found = answer(&source);
        assert!(found.messages.is_empty(), "{:?}", found.messages);
        assert!(found.undecided.is_empty(), "{:?}", found.undecided);
    });
}

/// The same, and the two sides exchanged: `E` has an empty list and `F` a filled one.
fn both_orders(cases: &mut Cases, lines: &str, empty: &str, filled: &str) {
    for (first, second) in [(empty, filled), (filled, empty)] {
        settled(cases, &lines.replace('E', first).replace('F', second));
    }
}

#[test]
fn a_second_assignment_settles_the_list() {
    let mut cases = Cases::default();
    for (lines, empty, filled) in [
        ("x = E\nx = F\ny: list[int] = x[0]", "([], 1)", "([2], 1)"),
        (
            "x = E\nx = F\ny: list[int] = x[\"a\"]",
            "{\"a\": []}",
            "{\"a\": [2]}",
        ),
        (
            "x = E\nif c:\n    x = F\ny: list[int] = x[0]",
            "([], 1)",
            "([2], 1)",
        ),
        (
            "x = E\nwhile c:\n    x = F\ny: list[int] = x[0]",
            "([], 1)",
            "([2], 1)",
        ),
        (
            "x = E\nfor i in 0 to 3:\n    x = F\ny: list[int] = x[0]",
            "([], 1)",
            "([2], 1)",
        ),
        (
            "x = E\nmatch n:\n    case 0:\n        x = F\n    case _:\n        pass\ny: list[int] = x[0]",
            "([], 1)",
            "([2], 1)",
        ),
        (
            "x = E\nloop:\n    x = F\n    break\ny: list[int] = x[0]",
            "([], 1)",
            "([2], 1)",
        ),
        (
            "x = E\nx = F\ny: list[int] = x[0][0]",
            "(([], 1), 2)",
            "(([2], 1), 2)",
        ),
        (
            "a, b = E, 1\na = F\ny: list[int] = a[0]",
            "([], 1)",
            "([2], 1)",
        ),
    ] {
        both_orders(&mut cases, lines, empty, filled);
    }
    cases.finish();
}

#[test]
fn a_choice_settles_the_list() {
    let mut cases = Cases::default();
    for (lines, empty, filled) in [
        (
            "x = E if c else F\nx[0].append(1)\ny: list[int] = x[0]",
            "([], 1)",
            "([], 1)",
        ),
        (
            "x = E if c else F\ny: list[int] = x[0]",
            "([], 1)",
            "([2], 1)",
        ),
        (
            "x = match n:\n    case 0 => E\n    case _ => F\ny: list[int] = x[0]",
            "([], 1)",
            "([2], 1)",
        ),
        (
            "x = loop:\n    if c:\n        break E\n    break F\ny: list[int] = x[0]",
            "([], 1)",
            "([2], 1)",
        ),
        (
            "x = E if c else F\ny: list[int] = x[\"a\"]",
            "{\"a\": []}",
            "{\"a\": [2]}",
        ),
    ] {
        both_orders(&mut cases, lines, empty, filled);
    }
    for lines in [
        "x = ([], 1) if c else ([], 1)\nx[0].append(1)",
        "x = ([], 1) if c else ([], 1)\ny = x[0]\ny.append(1)",
    ] {
        settled(&mut cases, lines);
    }
    cases.finish();
}

#[test]
fn evidence_that_does_not_fit_names_its_first_place() {
    let mut cases = Cases::default();
    for (lines, first) in [
        ("x = ([], 1)\nx = ([\"a\"], 1)\nx = ([2], 1)", "\"a\""),
        ("x = ([], 1)\nx = ([2], 1)\nx = ([\"a\"], 1)", "2"),
        ("x = {1: []}\nx = {1: [\"a\"]}\nx = {1: [2]}", "\"a\""),
    ] {
        let source = function(PARAMS, lines);
        cases.case(lines, || {
            let found = report(&source, 1);
            assert_eq!(found[0].code(), "M2008", "{}", found[0].words());
            assert!(
                found[0].related.iter().any(|place| place.contains(first)),
                "no place of {first}: {:?}",
                found[0].related
            );
        });
    }
    cases.finish();
}

#[test]
fn two_values_stay_two_values() {
    let mut cases = Cases::default();
    for lines in [
        "x = ([], 1)\ny = ([], 1)\nx = ([2], 1)\ny = ([\"a\"], 1)\nn2: int = x[0][0]\ns: str = y[0][0]",
        "x = ([], 1)\ny = ([], 1)\ny = ([\"a\"], 1)\nx = ([2], 1)\nn2: int = x[0][0]\ns: str = y[0][0]",
    ] {
        settled(&mut cases, lines);
    }
    cases.finish();
}
