//! A comment line before a closing bracket is no element (1.N3). It stands as deep as the elements
//! and changes nothing about them, with and without a last comma in the source.
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};

const PAID: &str = "student.has_paid_every_fee_of_the_year";
const PASSED: &str = "student.has_passed_the_entrance_examination";
const ENROLLED: &str = "student.is_enrolled";

/// Formats a text with `~` for the place of the last comma, once with it and once without.
fn with_and_without_comma(text: &str) -> String {
    let [with, without] = [",", ""].map(|comma| formatted_inside(&text.replace('~', comma)));
    assert_eq!(with, without, "the comma changes the layout of\n{text}");
    with
}

#[test]
fn it_stands_as_deep_as_several_elements() {
    let all = format!("{PAID} and {PASSED} and {ENROLLED}");
    let broken = format!("{PAID}\n        and {PASSED}\n        and {ENROLLED}");
    for (open, close) in [("check(", ")"), ("[", "]"), ("(", ")"), ("{", "}")] {
        assert_eq!(
            with_and_without_comma(&format!(
                "x = {open}\n    student,\n    {all}~\n    # and student.is_local\n{close}"
            )),
            format!(
                "x = {open}\n    student,\n    {broken},\n    # and student.is_local\n{close}\n"
            ),
        );
    }
    // Several lines, below a comment that belongs to the end of the element.
    assert_eq!(
        with_and_without_comma(&format!(
            "x = f(\n  student,\n  {all}~ # today\n      # a\n\n # b\n)"
        )),
        format!("x = f(\n    student,\n    {broken},  # today\n    # a\n    # b\n)\n"),
    );
    // Also when the last element is broken in a bracket of its own.
    assert_eq!(
        with_and_without_comma(&format!("x = f(\n    student,\n    g({all})~\n    # a\n)")),
        format!(
            "x = f(\n    student,\n    g(\n        {PAID}\n        and {PASSED}\n        and {ENROLLED},\n    ),\n    # a\n)\n"
        ),
    );
}

/// The operators of an only element stand as deep as the element.
#[test]
fn it_does_not_count_as_a_second_element() {
    let all = format!("{PAID} and {PASSED} and {ENROLLED}");
    let broken = format!("{PAID}\n    and {PASSED}\n    and {ENROLLED}");
    for (open, close) in [("check(", ")"), ("[", "]"), ("{", "}")] {
        for (more, below) in [
            ("", "    # a\n"),
            (" # today", "    # a\n"),
            ("", "    # a\n    # b\n"),
        ] {
            let end = if more.is_empty() { "" } else { "  # today" };
            assert_eq!(
                with_and_without_comma(&format!("x = {open}\n    {all}~{more}\n{below}{close}")),
                format!("x = {open}\n    {broken},{end}\n{below}{close}\n"),
            );
        }
    }
    // A comment before the element does not count either.
    assert_eq!(
        with_and_without_comma(&format!("x = f(\n    # a\n    {all}~\n    # b\n)")),
        format!("x = f(\n    # a\n    {broken},\n    # b\n)\n"),
    );
}

#[test]
fn a_bracket_without_a_last_comma_follows_the_same_rule() {
    let all = format!("{PAID} and {PASSED} and {ENROLLED}");
    let broken = format!("{PAID}\n    and {PASSED}\n    and {ENROLLED}");
    assert_eq!(
        formatted_inside(&format!("x = (\n    {all}\n    # a\n)")),
        format!("x = (\n    {broken}\n    # a\n)\n"),
    );
    let sum = ["width_of_the_first_part_of_the_grid"; 3];
    assert_eq!(
        formatted_inside(&format!(
            "launch f(a) on gpu grid=(\n    1,\n    1,\n    {}\n    # a\n)",
            sum.join(" + ")
        )),
        format!(
            "launch f(a) on gpu grid=(\n    1,\n    1,\n    {}\n    # a\n)\n",
            sum.join("\n        + ")
        ),
    );
}

/// Brackets as people write them, with comments behind elements and on lines of their own.
/// `formatted` formats twice and compares.
#[test]
fn brackets_with_comments_are_stable() {
    // A fixed row of numbers, so that a failure comes again.
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize % below
    };
    for _ in 0..4_000 {
        let bracket = bracket(&mut next, 2);
        let [with, without] =
            [",", ""].map(|comma| formatted(&format!("X = {}\n", bracket.replace('~', comma))));
        assert_eq!(with, without, "the comma changes the layout of\n{bracket}");
    }
}

/// `~` stands for the place of each last comma.
fn bracket(next: &mut impl FnMut(usize) -> usize, deeper: usize) -> String {
    const NAMES: [&str; 5] = [
        "id",
        "price_of_the_order",
        PAID,
        "weight.of",
        "shipping_cost_to_the_customer",
    ];
    const OPERATORS: [&str; 5] = [" + ", " * ", " and ", " == ", "\n + "];
    let (open, close) = [("f(", ")"), ("[", "]"), ("load_grade(", ")")][next(3)];
    let mut text = format!("{open}\n");
    let count = 1 + next(3);
    for element in 1..=count {
        if next(4) == 0 {
            text += "    # before\n";
        }
        text += "    ";
        for part in 0..1 + next(5) {
            if part > 0 {
                text += OPERATORS[if part == 1 {
                    next(5)
                } else {
                    [0, 1, 4][next(3)]
                }];
            }
            text += &match next(6) {
                0 if deeper > 0 => bracket(next, deeper - 1),
                1 => format!("{}(id)", NAMES[next(5)]),
                _ => NAMES[next(5)].to_string(),
            };
        }
        text += if element < count { "," } else { "~" };
        text += ["\n", "\n", " # behind\n"][next(3)];
    }
    for _ in 0..next(3) {
        text += "    # after\n";
    }
    text + close
}
