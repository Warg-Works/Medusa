//! M26.15.3: the help for a constant keeps the calculation.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, help};
use findings::report;

/// Every compound operator, by its sign.
const OPERATORS: [&str; 12] = [
    "+", "-", "*", "/", "//", "%", "**", "&", "|", "^", "<<", ">>",
];

/// A value, and whether it has to stand in parentheses.
const VALUES: [(&str, bool); 13] = [
    ("1 + 2", true),
    ("1 - 2", true),
    ("2 * 3", true),
    ("2 ** 3", true),
    ("~2", true),
    ("1 if LIMIT > 0 else 2", true),
    ("(1 + 2)", false),
    ("2", false),
    ("n", false),
    ("len(xs)", false),
    ("xs[0]", false),
    ("r.a", false),
    ("f.a", false),
];

const HEAD: &str = "record R:\n    a: int\nLIMIT = 10\n";

fn program(line: &str) -> String {
    format!("{HEAD}fn f(n: int, xs: list[int], r: R, f: R):\n    {line}\n")
}

/// The value that the help puts behind `Use a new variable for `.
fn proposed(source: &str) -> String {
    let found = report(source, 1);
    assert_eq!(found[0].code(), "M2001", "{}", found[0].words());
    let lines = help(&found[0].value);
    let line = lines
        .iter()
        .find_map(|line| line.strip_prefix("Use a new variable for "))
        .unwrap_or_else(|| panic!("no such help: {lines:?}"));
    line.strip_suffix('.').unwrap_or(line).to_owned()
}

#[test]
fn the_value_keeps_its_place_in_the_calculation() {
    let mut cases = Cases::default();
    for operator in OPERATORS {
        for (value, grouped) in VALUES {
            if operator == "/" && value == "1 - 2" {
                continue;
            }
            let line = format!("LIMIT {operator}= {value}");
            let source = program(&line);
            cases.case(&line, || {
                let operand = if grouped {
                    format!("({value})")
                } else {
                    value.to_owned()
                };
                assert_eq!(proposed(&source), format!("LIMIT {operator} {operand}"));
            });
        }
    }
    cases.finish();
}

/// The suggestion means what a variable with the compound operator would mean.
#[test]
fn the_suggestion_has_the_value_of_the_update() {
    let mut cases = Cases::default();
    for (operator, value) in [
        ("*", "1 + 2"),
        ("-", "1 - 2"),
        ("//", "2 * 3"),
        ("**", "1 + 1"),
        ("<<", "1 + 1"),
    ] {
        let source = program(&format!("LIMIT {operator}= {value}"));
        cases.case(format!("{operator}= {value}"), || {
            let suggested = proposed(&source).replace("LIMIT", "v");
            let update = format!("fn f():\n    v = 10\n    v {operator}= {value}\n");
            let replaced = format!("fn f():\n    v = 10\n    w = {suggested}\n");
            assert_eq!(answer(&update).codes(), [""; 0], "{update}");
            assert_eq!(answer(&replaced).codes(), [""; 0], "{replaced}");
            let grouped = format!("v {operator} ({value})");
            assert_eq!(suggested, grouped);
        });
    }
    cases.finish();
}
