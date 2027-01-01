//! An operation on the element of a list that is still empty gets its type later.
//! @spec FR-3, FR-4, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{Example, FILE, accepts, body, observe, rejects, save};
use serde_json::Value;
use support::Folder;

const MAX: &str = "9223372036854775807";
const OVER_I64: &str = "9223372036854775807 + 1 exceeds the i64 maximum of 9223372036854775807";

/// The one error of a program, as message, cause and the text of each related
/// place. Its main place has to be the marked one.
fn told(marked: &str, code: &str) -> (Value, Value, Vec<String>) {
    let example = Example::new(marked);
    let folder = Folder::new();
    save(&folder, &example.source);
    let (plain, values) = observe(&folder, &["check", FILE], 1, 0);
    let value = &values[0];
    let related: Vec<_> = value["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| {
            let offset = |end: &str| place["span"][end]["offset"].as_u64().unwrap() as usize;
            offset("start")..offset("end")
        })
        .collect();
    example.compare(&plain, value, code, 0, &related);
    (
        value["message"].clone(),
        value["cause"].clone(),
        related
            .into_iter()
            .map(|range| example.source[range].to_owned())
            .collect(),
    )
}

#[test]
fn an_operation_and_what_follows_it_take_the_type_of_the_element() {
    types(
        &body(
            "A: u8 = 1\n«x» = []\n«y» = x[0] + «1»\n«z» = («y» * «2») - y\n«w» = +(z)\n«v» = w\nx.append(A)\nprint(«v»)",
        ),
        &["list[u8]", "u8", "u8", "u8", "u8", "u8", "u8", "u8", "u8"],
    );
    types(
        &body("B: i8 = 1\nx = []\n«y» = -x[0]\n«z» = «1» + y\nx.append(B)"),
        &["i8", "i8", "i8"],
    );
    types(
        &body("F: f32 = 1.0\nx = []\n«y» = x[0] / «2.0»\n«z» = x[0] * «2»\nx.append(F)"),
        &["f32", "f32", "f32", "f32"],
    );
    // Two open operands meet in the common type of their elements.
    types(
        &body(
            "A: u8 = 1\nB: i8 = 1\na = []\nb = []\n«c» = a[0] + b[0]\n«d» = c + «1»\nb.append(B)\na.append(A)",
        ),
        &["i16", "i16", "i16"],
    );
    types(
        "fn f(n: u16, flag: bool):\n    x = []\n    «y» = x[0] + 1\n    if flag:\n        x.append(n)\n    print(«y»)\n",
        &["u16", "u16"],
    );
}

#[test]
fn the_rules_for_a_known_operand_hold_once_the_element_is_known() {
    for lines in [
        "A: u8 = 1\nx = []\ny = x[0] + «300»\nz = y + 1\nx.append(A)",
        "A: u8 = 1\nx = []\ny = «300» * x[0]\nx.append(A)",
        "A: u8 = 1\nx = []\ny = x[0] + 1\nz = y + «300»\nx.append(A)",
        "A: u8 = 1\nx = []\nif False:\n    y = x[0] + «300»\nx.append(A)",
    ] {
        rejects(&body(lines), "M2010", &["u8"]);
    }
    types(
        &body("A: u8 = 1\nB: i8 = 1\nx = []\n«y» = x[0] + A\nx.append(B)"),
        &["i16"],
    );

    // Neither the operation nor what uses its result says anything further.
    for (open, known) in [
        (
            "B: i64 = 1\nC: f32 = 1.0\nx = []\ny = x[0] «+» C\nz = y + 1\nw = y * y\nx.append(B)",
            "B: i64 = 1\nC: f32 = 1.0\nx: list[i64] = []\ny = x[0] «+» C\nz = y + 1\nw = y * y\nx.append(B)",
        ),
        (
            "B: i64 = 1\nC: f32 = 1.0\nx = []\nif False:\n    y = x[0] «+» C\nx.append(B)",
            "B: i64 = 1\nC: f32 = 1.0\nx: list[i64] = []\nif False:\n    y = x[0] «+» C\nx.append(B)",
        ),
    ] {
        let late = told(&body(open), "M2011");
        assert_eq!(late.0, "Adding i64 and f32 could lose precision");
        assert_eq!(late, told(&body(known), "M2011"), "{open}");
    }
}

#[test]
fn names_mean_what_they_meant_at_the_operation() {
    // The inner k hides the outer one only as long as its block lasts.
    types(
        "fn f(flag: bool):\n    A: u8 = 1\n    x = []\n    k: u8 = 1\n    if flag:\n        k: f32 = 1.0\n        «y» = x[0] + k\n    x.append(A)\n",
        &["f32"],
    );
    // A later binding with the same name is another one.
    types(
        "fn f(flag: bool):\n    A: u8 = 1\n    x = []\n    if flag:\n        k: u8 = 1\n        «y» = x[0] + k\n    k: f32 = 1.0\n    x.append(A)\n",
        &["u8"],
    );
}

#[test]
fn an_open_operation_is_evidence_for_another_list() {
    types(
        &body(
            "A: u8 = 1\n«x» = []\n«w» = []\n«v» = []\nw.append(x[0] + 1)\nv.append(w[0] * 2)\nx.append(A)",
        ),
        &["list[u8]", "list[u8]", "list[u8]"],
    );
}

#[test]
fn without_evidence_only_the_list_is_reported() {
    for lines in [
        "«x» = []\ny = x[0] + 1",
        "«x» = []\ny = -x[0]\nz = (y * 2) + y\nw = z + 300",
        "«x» = []\nx.append(x[0] + 1)",
    ] {
        rejects(
            &body(lines),
            "M2007",
            &["Cannot infer the element type of x"],
        );
    }
    // A failed operand or element gives its own message and no other one.
    for lines in [
        "A: u8 = 1\nx = []\ny = x[0] + «missing»\nz = y + 1\nx.append(A)",
        "x = []\nx.append(«missing»)\ny = x[0] + 1\nz = y * 2",
    ] {
        rejects(&body(lines), "M2002", &["missing"]);
    }
}

#[test]
fn a_known_failure_is_reported_once_and_not_in_an_excluded_block() {
    let error = rejects(
        &body(&format!(
            "B: i64 = 1\nx = []\ny = x[0] + ({MAX} «+» 1)\nz = y + 1\nx.append(B)"
        )),
        "M2012",
        &[],
    );
    assert_eq!(error["message"], OVER_I64);
    accepts(&body(&format!(
        "B: i64 = 1\nx = []\nif False:\n    y = x[0] + ({MAX} + 1)\n    z = y + 1\nx.append(B)"
    )));
}

#[test]
fn many_waiting_operations_settle_with_the_element() {
    // One flat expression, and a run of names that each use the one before
    // twice: following them again at every use would never end.
    let mut lines = format!("A: u8 = 1\nx = []\ny0 = x[0]{}\n", " + 1".repeat(10000));
    for n in 1..=3000 {
        lines.push_str(&format!("y{n} = y{} + y{}\n", n - 1, n - 1));
    }
    lines.push_str("«last» = y3000\nx.append(A)");
    types(&body(&lines), &["u8"]);
}
