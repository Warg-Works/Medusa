//! M26.16.1: the result of a function type is a level, as each form that contains itself on
//! its right is (1.1).
//! @spec FR-1, NFR-2

mod support;

use std::thread;
use support::{parsed, problems};
use syntax::format;

/// `count` times `before`, then `middle`.
fn prefixed(head: &str, before: &str, count: usize, middle: &str) -> String {
    format!("{head}{}{middle}\n", before.repeat(count))
}

fn wrapped(head: &str, open: &str, close: &str, count: usize, middle: &str, tail: &str) -> String {
    format!(
        "{head}{}{middle}{}{tail}\n",
        open.repeat(count),
        close.repeat(count)
    )
}

/// `count` blocks inside each other, of which the function is the first.
fn blocks(count: usize) -> String {
    let mut out = String::from("fn f():\n");
    for level in 1..count {
        out.push_str(&"    ".repeat(level));
        out.push_str("loop:\n");
    }
    out.push_str(&"    ".repeat(count));
    out.push_str("pass\n");
    out
}

/// A name, a file with `count` of the form inside each other, and the largest count that
/// passes. A `case` stands in two blocks already.
type Form = (&'static str, fn(usize) -> String, usize);

const FORMS: [Form; 17] = [
    (
        "fn result",
        |n| prefixed("alias A = ", "fn() -> ", n, "int"),
        128,
    ),
    (
        "fn input",
        |n| wrapped("alias A = ", "fn(", ") -> int", n, "int", ""),
        128,
    ),
    ("minus", |n| prefixed("X = ", "-", n, "1"), 128),
    ("not", |n| prefixed("X = ", "not ", n, "a"), 128),
    ("tilde", |n| prefixed("X = ", "~", n, "1"), 128),
    ("power", |n| prefixed("X = ", "a ** ", n, "b"), 128),
    ("recovery", |n| prefixed("X = ", "a ?? ", n, "b"), 128),
    ("choice", |n| prefixed("X = ", "a if b else ", n, "c"), 128),
    ("closure", |n| prefixed("X = ", "a => ", n, "c"), 128),
    (
        "dyn",
        |n| wrapped("alias A = ", "dyn T[", "]", n, "int", ""),
        128,
    ),
    (
        "shared",
        |n| wrapped("alias A = ", "shared[", "]", n, "int", ""),
        128,
    ),
    (
        "weak",
        |n| wrapped("alias A = ", "weak[", "]", n, "int", ""),
        128,
    ),
    (
        "write",
        |n| wrapped("alias A = ", "G[write ", "]", n, "int", ""),
        128,
    ),
    (
        "union",
        |n| wrapped("alias A = ", "(int | ", ")", n, "str", ""),
        128,
    ),
    (
        "list",
        |n| wrapped("alias A = ", "list[", "]", n, "int", ""),
        128,
    ),
    (
        "pattern",
        |n| {
            wrapped(
                "fn f(v: int):\n    match v:\n        case ",
                "(",
                ")",
                n,
                "x",
                ":\n            pass",
            )
        },
        126,
    ),
    ("blocks", blocks, 128),
];

/// The codes of the messages and whether `fmt` prints the file, on a stack as small as a
/// thread of the program has.
fn read(text: String) -> (Vec<String>, bool) {
    thread::Builder::new()
        .stack_size(8 << 20)
        .spawn(move || {
            let codes = problems(&text)
                .iter()
                .map(|line| line.split(' ').next().unwrap().to_owned())
                .collect();
            (codes, format(&parsed(&text)).is_some())
        })
        .unwrap()
        .join()
        .expect("the parser ends without a crash")
}

/// Each form at its limit passes, and one more gives one M1013 that `fmt` does not print.
fn hold(forms: &[Form], far: bool) {
    let mut failed = Vec::new();
    for (name, form, limit) in forms {
        // The indentation of blocks grows with their square, so they stop far earlier.
        let many = if *name == "blocks" { 1_000 } else { 20_000 };
        let cases = if far {
            vec![(many, false)]
        } else {
            vec![(*limit, true), (limit + 1, false)]
        };
        for (count, passes) in cases {
            let (codes, printed) = read(form(count));
            let right = if passes {
                codes.is_empty() && printed
            } else {
                codes == ["M1013"] && !printed
            };
            if !right {
                let some: Vec<&String> = codes.iter().take(3).collect();
                failed.push(format!("{count} of {name}: {some:?}, printed {printed}"));
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn a_function_result_is_a_level() {
    hold(&FORMS[..1], false);
}

#[test]
fn each_form_that_contains_itself_on_its_right_has_the_limit() {
    hold(&FORMS[1..], false);
}

#[test]
fn twenty_thousand_function_results_end_with_a_message() {
    hold(&FORMS[..1], true);
}

#[test]
fn twenty_thousand_of_each_other_form_end_with_a_message() {
    hold(&FORMS[1..], true);
}
