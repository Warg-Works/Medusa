//! Which of several equally long brackets breaks (1.N3). The choice counts brackets, so a comma
//! that the formatter adds cannot change it.
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};
use std::time::{Duration, Instant};

#[test]
fn the_middle_one_of_equally_long_brackets_breaks() {
    let a = "a".repeat(39);
    for (text, expected) in [
        // The second of two, the second of three, the third of four.
        (
            format!("x = {a}(1) + {a}(2) + c.d.e"),
            format!("x = {a}(1) + {a}(\n    2,\n) + c.d.e\n"),
        ),
        (
            format!("x = {a}(1) + f(2) + {a}(3)"),
            format!("x = {a}(1) + f(\n    2,\n) + {a}(3)\n"),
        ),
        (
            format!("x = {a}(1) + f(2) + f(3) + {a}(4)"),
            format!("x = {a}(1) + f(2) + f(\n    3,\n) + {a}(4)\n"),
        ),
        // Neither the number of tokens in a bracket nor what stands between them counts.
        (
            format!("x = {a}(bcdefg) + f([-1,-2]) + {a}(b.c.d) + e.f.g.h"),
            format!("x = {a}(bcdefg) + f(\n    [-1, -2],\n) + {a}(b.c.d) + e.f.g.h\n"),
        ),
        (
            format!("x = {a}(-1) + {a}(ab) + c.d.e.f.g.h"),
            format!("x = {a}(-1) + {a}(\n    ab,\n) + c.d.e.f.g.h\n"),
        ),
        // A longer one still comes first, and brackets without content do not count.
        (
            format!("x = {a}(12) + f(3) + {a}(4)"),
            format!("x = {a}(\n    12,\n) + f(3) + {a}(4)\n"),
        ),
        (
            format!("x = f() + {a}(1) + {a}(2) + g()"),
            format!("x = f() + {a}(1) + {a}(\n    2,\n) + g()\n"),
        ),
    ] {
        assert_eq!(formatted_inside(&text), expected, "{text}");
    }
}

/// The two lines of the review of M2. One alternated between two texts, one settled later.
#[test]
fn a_comma_from_the_formatter_does_not_choose_another_bracket() {
    for (text, expected) in [
        (
            "total = load_grade(id) - normalize_rate(dx) + normalize_rate - normalize_rate(-1) - shipping_cost(-1) - load_grade(-1) + shipping_cost(-2)",
            "total = load_grade(id) - normalize_rate(\n    dx,\n) + normalize_rate - normalize_rate(-1) - shipping_cost(\n    -1,\n) - load_grade(-1) + shipping_cost(-2)\n",
        ),
        (
            "total = price(-1) - first_total(10) - shipping_cost(-2) * weight(-1) * load_grade(10) * scale(-1)",
            "total = price(-1) - first_total(10) - shipping_cost(-2) * weight(\n    -1,\n) * load_grade(10) * scale(-1)\n",
        ),
    ] {
        assert_eq!(formatted_inside(text), expected, "{text}");
    }
}

/// `formatted` formats twice and compares.
#[test]
fn any_long_line_is_stable() {
    const NAMES: [&str; 6] = [
        "id",
        "price",
        "weight.of",
        "load_grade",
        "f",
        "shipping_cost",
    ];
    const VALUES: [&str; 12] = [
        "-1", "10", "id", "dx", "(a)", "a.b", "abc", "(a,)", "[1]", "a, b", "f(1)", "",
    ];
    const OPERATORS: [&str; 5] = [" + ", " - ", " * ", " and ", ", "];
    // A fixed row of numbers, so that a failure comes again.
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize % below
    };
    for round in 0..4_000 {
        let mut line = String::new();
        for part in 0..6 + next(12) {
            if part > 0 {
                // Only brackets hold a comma.
                line += OPERATORS[next(if round % 2 == 0 { 4 } else { 5 })];
            }
            line += NAMES[next(NAMES.len())];
            if next(4) > 0 {
                line += &format!("({})", VALUES[next(VALUES.len())]);
            }
        }
        let text = if round % 2 == 0 {
            format!("x = {line}")
        } else {
            format!("x = f({line})[0]")
        };
        formatted_inside(&text);
    }
}

#[test]
fn a_long_chain_of_equal_brackets_takes_time_by_its_length_only() {
    let time = |count: usize| {
        let parsed = support::parsed(&format!("X = {}1\n", "g(-1) + ".repeat(count)));
        let start = Instant::now();
        assert!(syntax::format(&parsed).is_some());
        start.elapsed()
    };
    let (short, long) = (time(1_000), time(12_000));
    assert!(
        long < short * 40 + Duration::from_millis(50),
        "{short:?} and {long:?}"
    );
    formatted(&format!("X = {}1\n", "g(-1) + ".repeat(1_000)));
}
