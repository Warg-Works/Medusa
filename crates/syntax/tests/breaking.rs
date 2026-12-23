//! A line that is longer than 100 columns is broken in its brackets (D-31).
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};

const A: &str = "first_argument_with_a_name";
const B: &str = "second_argument_with_a_name";
const C: &str = "third_argument_with_a_name";
const D: &str = "fourth_argument_with_a_name";

#[test]
fn a_line_has_100_columns() {
    // 4 columns of indentation and 96 of text.
    let line = format!("x = f({}, b)", "a".repeat(86));
    assert_eq!(line.len(), 96);
    assert_eq!(formatted_inside(&line), format!("{line}\n"));
    assert_eq!(
        formatted_inside(&line.replace(", b", ", bc")),
        format!("x = f(\n    {},\n    bc,\n)\n", "a".repeat(86))
    );
    // A column is a character, not a byte.
    let wide = format!("x = f(\"{}\", b)", "é".repeat(84));
    assert_eq!(formatted_inside(&wide), format!("{wide}\n"));
    // A comment at the end of a line does not break it.
    let comment = format!("{line}  # {}", "c".repeat(80));
    assert_eq!(formatted_inside(&comment), format!("{comment}\n"));
}

#[test]
fn lines_are_joined_when_they_fit() {
    assert_eq!(
        formatted_inside("x = f(\n    a,\n    b,\n)"),
        "x = f(a, b)\n"
    );
    assert_eq!(formatted_inside("x = (a\n    + b)"), "x = (a + b)\n");
    assert_eq!(formatted_inside("x = (\n    a,\n)"), "x = (a,)\n");
}

#[test]
fn a_broken_list_has_one_element_in_each_line_and_a_last_comma() {
    assert_eq!(
        formatted_inside(&format!("x = f({A}, {B}, {C}, {D})")),
        format!("x = f(\n    {A},\n    {B},\n    {C},\n    {D},\n)\n")
    );
    assert_eq!(
        formatted_inside(&format!("x = {{{A}: 1, {B}: 2, {C}: 3, {D}: 4}}")),
        format!("x = {{\n    {A}: 1,\n    {B}: 2,\n    {C}: 3,\n    {D}: 4,\n}}\n")
    );
}

#[test]
fn numbers_fill_their_lines() {
    let numbers: Vec<String> = (100..140).map(|number| number.to_string()).collect();
    let text = formatted(&format!("TABLE = [{}]\n", numbers.join(",")));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "TABLE = [");
    // 19 numbers with a comma and a space take 95 columns, less the last space.
    assert_eq!(lines[1], format!("    {},", numbers[..19].join(", ")));
    assert_eq!(lines[2], format!("    {},", numbers[19..38].join(", ")));
    assert_eq!(lines[3], "    138, 139,");
    assert_eq!(lines[4..], ["]"]);
}

#[test]
fn the_longest_bracket_breaks_first_and_then_what_is_in_it() {
    assert_eq!(
        formatted_inside(&format!("x = f(a).g(b, h({A}, {B}, {C}), {A} + 1)[0]")),
        format!("x = f(a).g(\n    b,\n    h({A}, {B}, {C}),\n    {A} + 1,\n)[0]\n")
    );
    assert_eq!(
        formatted_inside(&format!("x = g(b, h({A}, {B}, {C}, {D}))")),
        format!(
            "x = g(\n    b,\n    h(\n        {A},\n        {B},\n        {C},\n        {D},\n    ),\n)\n"
        )
    );
}

#[test]
fn a_signature_breaks_its_parameters_first() {
    assert_eq!(
        formatted(&format!(
            "fn f[Element: Orderable](a: int, *, b: int) -> result[{A}, {B}, {C}, {D}]:\n    pass\n"
        ).replace(", fourth_argument_with_a_name", "")),
        format!(
            "fn f[Element: Orderable](\n    a: int,\n    *,\n    b: int,\n) -> result[{A}, {B}, {C}]:\n    pass\n"
        )
    );
}

#[test]
fn an_expression_in_brackets_breaks_before_its_operators() {
    assert_eq!(
        formatted_inside(&format!(
            "if ({A} and {B} and not {C} and f({D}) > 1):\n    pass"
        )),
        format!("if (\n    {A}\n    and {B}\n    and not {C}\n    and f({D}) > 1\n):\n    pass\n")
    );
    assert_eq!(
        formatted_inside(&format!("x = ({A} + {B} if {C} else {D})")),
        format!("x = (\n    {A} + {B}\n    if {C}\n    else {D}\n)\n")
    );
    // Beside other elements the next lines are one step deeper.
    assert_eq!(
        formatted_inside(&format!("x = f(a, {A} + {B} + {C} + {D})")),
        format!("x = f(\n    a,\n    {A}\n        + {B}\n        + {C}\n        + {D},\n)\n")
    );
}

#[test]
fn a_comprehension_breaks_before_for_and_if() {
    assert_eq!(
        formatted_inside(&format!("x = [f({A}, {B}) for {C} in xs if {D}]")),
        format!("x = [\n    f({A}, {B})\n    for {C} in xs\n    if {D}\n]\n")
    );
}

#[test]
fn no_comma_where_the_grammar_has_none() {
    assert_eq!(
        formatted_inside(&format!("launch f(a) on gpu grid=(g({A}), {B}, {C})")),
        format!("launch f(a) on gpu grid=(\n    g({A}),\n    {B},\n    {C}\n)\n")
    );
    assert_eq!(
        formatted(&format!("alias A = fn({A}, {B}, {C}, {D}) -> int\n")),
        format!("alias A = fn(\n    {A},\n    {B},\n    {C},\n    {D}\n) -> int\n")
    );
}

#[test]
fn what_has_no_bracket_stays_long() {
    let text = format!("x = {A} + {B} + {C} + {D}\n");
    assert_eq!(formatted_inside(&text), text);
    let text = format!("x = \"{}\"\n", "a".repeat(120));
    assert_eq!(formatted_inside(&text), text);
}

#[test]
fn a_string_with_several_lines_counts_by_its_lines() {
    let text = format!(
        "x = f(\"\"\"{}\n{}\"\"\", a)\n",
        "a".repeat(80),
        "b".repeat(80)
    );
    assert_eq!(
        formatted(&format!("fn g():\n    {text}")),
        format!("fn g():\n    {text}")
    );
}

#[test]
fn time_grows_with_the_length_only() {
    use std::time::{Duration, Instant};
    let time = |text: &str| {
        let parsed = support::parsed(text);
        let start = Instant::now();
        assert!(syntax::format(&parsed).is_some());
        start.elapsed()
    };
    let list = |count: usize| format!("X = f({})\n", "g(aa, [bb, cc]), ".repeat(count));
    let deep = |count: usize| {
        format!(
            "X = {}{A}, {B}, {C}, {D}{}\n",
            "f(".repeat(count),
            ")".repeat(count)
        )
    };
    let (short, long) = (time(&list(1_000)), time(&list(12_000)));
    assert!(
        long < short * 40 + Duration::from_millis(50),
        "{short:?} and {long:?}"
    );
    assert!(time(&deep(100)) < Duration::from_secs(1));
}
