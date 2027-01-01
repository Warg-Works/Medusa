//! The parts of an open value are open too, and are checked when it settles.
//! @spec FR-3, NFR-2
mod findings;
mod occurrences;
mod places;
mod semantics;
mod support;
use findings::at;
use occurrences::types;
use places::later;

/// `x = []`, these lines and then the evidence for `x`.
fn program(lines: &str, evidence: &str) -> String {
    let mut source = String::from("fn f():\n    x = []\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source.push_str(&format!("    x.append({evidence})\n"));
    source
}

/// Each way to take a pair apart, into `a` and `b` that are used in `@`.
const WAYS: [(&str, &str); 5] = [
    ("(a, b) = x[0]\n@", "(1, \"s\")"),
    ("for (a, b) in x:\n    @", "(1, \"s\")"),
    ("_ = [@ for (a, b) in x]", "(1, \"s\")"),
    ("y = (x[0], 1)\n(a, c) = y\n(k, b) = a\n@", "(1, \"s\")"),
    ("match x[0]:\n    case (a, b):\n        @", "(1, \"s\")"),
];

#[test]
fn each_part_gets_the_type_of_the_whole_when_it_settles() {
    for (way, evidence) in WAYS {
        for part in ["a", "b"] {
            // A comprehension holds the use itself and not a statement.
            let statement = if way.starts_with("_ = [") { "" } else { "_ = " };
            let lines = way.replace('@', &format!("{statement}{part}.«nope»"));
            at(&program(&lines, evidence), &["M2009"]);
        }
    }
}

#[test]
fn a_part_is_checked_where_it_is_used() {
    at(
        &program("(a, b) = x[0]\n«z»: str = a", "(1, \"s\")"),
        &["M2030"],
    );
    at(
        &program("(a, b) = x[0]\n«n»: int = b", "(1, \"s\")"),
        &["M2030"],
    );
    types(
        &program("(a, b) = x[0]\n_ = «a»\n_ = «b»", "(1, \"s\")"),
        &["i64", "str"],
    );
}

#[test]
fn a_list_and_nested_targets_are_taken_apart() {
    at(&program("a, b = x\n«z»: str = a", "1"), &["M2030"]);
    at(&program("a, b = x\n_ = b.«nope»", "1"), &["M2009"]);
    types(&program("a, b = x\n_ = «a»\n_ = «b»", "1"), &["i64", "i64"]);
    at(
        &program("(a, (b, c)) = x[0]\n«z»: str = c", "(1, (\"s\", 2))"),
        &["M2030"],
    );
    types(
        &program("(a, (b, c)) = x[0]\n_ = «b»\n_ = «c»", "(1, (\"s\", 2))"),
        &["str", "i64"],
    );
}

#[test]
fn a_binding_pattern_of_a_match_is_open_too() {
    at(
        &program("match x[0]:\n    case k:\n        _ = k.«nope»", "1"),
        &["M2009"],
    );
    types(
        &program("match x[0]:\n    case k:\n        _ = «k»", "\"s\""),
        &["str"],
    );
}

#[test]
fn a_wrong_shape_is_reported_once_when_it_settles() {
    for (lines, evidence) in [
        ("(a, b) = «x[0]»", "3"),
        ("(a, b) = «x[0]»\n_ = a.nope\n_ = b.nope", "3"),
        ("(a, b) = x[0]\n_ = a.nope", "(1, 2, 3)"),
        ("for (a, b) in x:\n    _ = a.nope", "3"),
        ("_ = [a.nope for (a, b) in x]", "3"),
    ] {
        let marked = lines.replace(['«', '»'], "");
        let source = program(&marked, evidence);
        let found = findings::report(&source, 1);
        assert_eq!(found[0].code(), "M2034", "{source}");
    }
}

#[test]
fn a_part_can_be_the_evidence_for_another_list() {
    at(
        &program(
            "(a, b) = x[0]\nys = []\nys.append(a)\n«s»: str = ys[0]",
            "(1, 2)",
        ),
        &["M2030"],
    );
}

#[test]
fn parts_of_an_undecided_value_wait_for_the_same_module() {
    later(
        "fn id[T](x: T) -> T = x\nfn f():\n    (a, b) = id((1, 2))\n    _ = «a»\n    _ = «b»\n",
        "M7",
    );
}
