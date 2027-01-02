//! An update or a write with an open value is checked when the element settles.
//! @spec FR-3, FR-4, NFR-2
mod findings;
mod occurrences;
mod semantics;
mod support;
use findings::{Told, at, related, report};
use occurrences::types;

/// Each operator with a right side that it does not take beside an `int`.
const OPERATORS: [(&str, &str); 13] = [
    ("+=", "\"a\""),
    ("-=", "\"a\""),
    ("*=", "\"a\""),
    ("/=", "2"),
    ("//=", "0"),
    ("%=", "0"),
    ("@=", "1"),
    ("**=", "-1"),
    ("&=", "1.5"),
    ("|=", "1.5"),
    ("^=", "1.5"),
    ("<<=", "65"),
    (">>=", "65"),
];

/// The code, message, cause and main text of each error.
fn said(found: &[Told]) -> Vec<(String, String, String, String)> {
    found
        .iter()
        .map(|told| {
            (
                told.code().to_owned(),
                told.value["message"].to_string(),
                told.value["cause"].to_string(),
                told.at.clone(),
            )
        })
        .collect()
}

fn program(first: &str, second: &str, third: &str) -> String {
    let mut source = String::from("fn f(d: list[int]):\n");
    for part in [first, second, third] {
        for line in part.lines() {
            source.push_str(&format!("    {line}\n"));
        }
    }
    source
}

/// One message when the element type was written, and the same one when the
/// evidence follows the use or stands before it.
fn waits(element: &str, value: &str, usage: &str) {
    let written = format!("x: list[{element}] = []");
    let evidence = format!("x.append({value})");
    let expected = said(&report(&program(&written, usage, ""), 1));
    for source in [
        program("x = []", usage, &evidence),
        program("x = []", &evidence, usage),
    ] {
        assert_eq!(said(&report(&source, 1)), expected, "{source}");
    }
}

#[test]
fn an_update_of_an_open_place_waits() {
    for (operator, right) in OPERATORS {
        waits("int", "1", &format!("x[0] {operator} {right}"));
    }
}

#[test]
fn an_update_of_an_open_name_waits() {
    for (operator, right) in OPERATORS {
        waits("int", "1", &format!("n = x[0]\nn {operator} {right}"));
    }
}

#[test]
fn an_open_right_side_waits() {
    for (operator, _) in OPERATORS {
        waits("str", "\"a\"", &format!("k = 1\nk {operator} x[0]"));
        waits("str", "\"a\"", &format!("d[0] {operator} x[0]"));
    }
}

#[test]
fn two_open_sides_wait() {
    for (operator, _) in OPERATORS {
        // Two texts can be added.
        let (element, value) = if operator == "+=" {
            ("bool", "True")
        } else {
            ("str", "\"a\"")
        };
        waits(element, value, &format!("x[0] {operator} x[1]"));
        waits(
            element,
            value,
            &format!("n = x[0]\nm = x[1]\nn {operator} m"),
        );
    }
}

#[test]
fn an_update_in_a_loop_before_the_evidence_waits() {
    for (operator, right) in OPERATORS {
        waits(
            "int",
            "1",
            &format!("for i in 0 to 3:\n    x[0] {operator} {right}"),
        );
    }
}

#[test]
fn a_literal_takes_the_type_of_its_open_target() {
    types(
        "fn f():\n    x = []\n    x[0] += «5»\n    n = x[0]\n    n -= «1»\n    x.append(u8(1))\n",
        &["u8", "u8"],
    );
    waits("u8", "u8(1)", "x[0] += 300");
    waits("u8", "u8(1)", "n = x[0]\nn *= 300");
}

#[test]
fn an_open_element_written_to_a_place_is_compared() {
    let head = "record P:\n    field: int\nfn f(d: list[int], p: P):\n    x = []\n";
    for place in ["d[0]", "p.field"] {
        // The place takes an int, so it gives x its type.
        related(
            &format!("{head}    {place} = ‹x[0]›\n    x.append(«\"a\"»)\n"),
            "M2008",
        );
        // With the evidence in front, the place is wrong.
        let found = at(
            &format!("{head}    x.append(\"a\")\n    «{place}» = x[0]\n"),
            &["M2030"],
        );
        assert!(!found[0].related.is_empty(), "{place}");
    }
    related(
        &format!("{head}    d[0], d[1] = ‹x[0]›, x[0]\n    x.append(«\"a\"»)\n"),
        "M2008",
    );
    at(
        &format!("{head}    x.append(\"a\")\n    «d[0]», «d[1]» = x[0], x[0]\n"),
        &["M2030", "M2030"],
    );
}

#[test]
fn the_type_of_a_place_does_not_wait_for_its_index() {
    let id = "fn id[T](x: T) -> T = x\n";
    at(
        "fn f(d: list[int]):\n    x = []\n    «d[x[0]]» = \"a\"\n    x.append(0)\n",
        &["M2030"],
    );
    at(
        &format!("{id}fn f(d: list[int]):\n    «d[id(0)]» = \"a\"\n"),
        &["M2030"],
    );
    at(
        &format!("{id}fn f(d: list[int]):\n    «z»: str = d[id(0)]\n"),
        &["M2030"],
    );
    // A wrong index has the one message (D-47).
    at(
        "fn f(d: list[int]):\n    x = []\n    d[«x[0]»] = \"a\"\n    x.append(\"b\")\n",
        &["M2018"],
    );
}
