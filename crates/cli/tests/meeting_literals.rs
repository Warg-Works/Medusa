//! A literal takes the type of the typed value that it has to agree with (D-40).
//! @spec FR-3, FR-4, NFR-2
mod findings;
mod occurrences;
mod semantics;
mod support;
use findings::at;
use occurrences::types;
use semantics::{accepts, rejects};

#[test]
fn a_comparison_gives_the_literal_the_type_of_the_other_side() {
    for (kind, test) in [
        ("f32", "x > 1"),
        ("f32", "1 > x"),
        ("f32", "x == 0.5"),
        ("f64", "x > 0"),
        ("int", "0 < x < 3"),
        ("int", "1 == x"),
        ("int", "x == 1"),
        ("u64", "x == 18446744073709551615"),
        ("u64", "18446744073709551615 == x"),
        ("u8", "0 < x < 300"),
        ("char", "x == 'a'"),
        ("char", "\"a\" != x"),
    ] {
        accepts(&format!("fn f(x: {kind}) -> bool = {test}\n"));
    }
}

#[test]
fn an_integer_outside_of_an_integer_type_compares_but_stays_unknown() {
    at(
        "fn f(x: u8):\n    if x == 300:\n        _ = u8(255) «+» 1\n",
        &["M2012"],
    );
    accepts("fn f(x: u8) -> bool = x == 300\n");
}

#[test]
fn a_comparison_of_kinds_that_do_not_meet_stays_rejected() {
    at("fn f(x: int) -> bool = x «>» 0.5\n", &["M2011"]);
    at("fn f(x: f32) -> bool = x «>» 1 + 1\n", &["M2011"]);
    for test in ["x == \"ab\"", "\"\" == x"] {
        findings::report(&format!("fn f(x: char) -> bool = {test}\n"), 1);
    }
    accepts("fn f(x: f32) -> bool = x > 1\n");
}

#[test]
fn the_arms_of_a_conditional_and_the_breaks_of_a_loop_agree() {
    let take = "fn g(n: u8):\n    pass\n";
    accepts(&format!(
        "{take}fn f(flag: bool, x: u8):\n    g(0 if flag else x)\n    a = 0 if flag else x\n    g(a)\n    b = x if flag else 0\n    g(b)\n"
    ));
    accepts("fn f(flag: bool, x: f32) -> f32 = x if flag else 0\n");
    for (first, second) in [("0", "x"), ("x", "0")] {
        accepts(&format!(
            "{take}fn f(flag: bool, x: u8):\n    a = loop:\n        if flag:\n            break {first}\n        break {second}\n    g(a)\n"
        ));
    }
    at(
        "fn f(flag: bool, x: u8):\n    a = x if flag else «300»\n",
        &["M2010"],
    );
    at(
        "fn f(flag: bool, x: u8):\n    a = loop:\n        if flag:\n            break «300»\n        break x\n",
        &["M2010"],
    );
    // The expected type of the whole expression goes first.
    at(
        "fn f(flag: bool) -> u8:\n    return 1 if flag else «300»\n",
        &["M2010"],
    );
}

#[test]
fn minimum_and_maximum_of_two_values_need_one_type() {
    types(
        "fn f(x: f64, y: u8, xs: list[u16]):\n    «a» = max(0, x)\n    «b» = min(200, y)\n    «c» = max(1, 2.5)\n    «d» = max(xs)\n    «e» = min(xs)\n",
        &["f64", "u8", "f64", "u16", "u16"],
    );
    accepts("fn f(x: f64) -> f64 = max(0, x)\n");
    accepts("fn f(x: u8) -> u8 = min(x, 200)\n");
    rejects("fn f(x: f64) -> ‹int› = «max(0, x)»\n", "M2026", &["f64"]);
    at("fn f(x: u8, y: i16):\n    _ = max(x, «y»)\n", &["M2025"]);
    at("fn f():\n    _ = max(1, «\"a\"»)\n", &["M2025"]);
    at("fn f(x: u8):\n    _ = min(x, «300»)\n", &["M2010"]);
}

#[test]
fn two_literals_meet_as_well() {
    types(
        "fn f(flag: bool):\n    «a» = 1 if flag else 2.5\n    «b» = 2.5 if flag else 1\n    «c» = [1, 2.5]\n",
        &["f64", "f64", "list[f64]"],
    );
    accepts("fn f() -> bool = 1 < 1.5\n");
}

#[test]
fn a_known_comparison_still_decides_its_branch() {
    accepts("fn f():\n    HALF: f32 = 0.5\n    if HALF > 1:\n        _ = u8(255) + 1\n");
    accepts("fn f():\n    LIMIT: u8 = 10\n    if 20 < LIMIT:\n        _ = u8(255) + 1\n");
    at(
        "fn f():\n    HALF: f32 = 0.5\n    if HALF < 1:\n        _ = u8(255) «+» 1\n",
        &["M2012"],
    );
}
