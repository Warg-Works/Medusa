//! M4.3.2: a variable is read only after it has a value on every path.
//! @spec FR-11, NFR-2
mod ownership;
mod semantics;
mod support;

use ownership::{help, messages, passes, rejects, report, says};
use serde_json::json;

fn function(params: &str, lines: &str) -> String {
    let mut source = format!("fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn the_message_of_a_value_in_one_arm_is_the_planned_one() {
    let source = "fn show(ready: bool):\n    count: int\n    if ready:\n        count = 1\n    print(count)\n";
    let (plain, values) = report(source, 1);
    assert_eq!(
        plain,
        "error[M3105]: Cannot read count before it has a value\n  --> main.dusa:5:11\n   |\n 5 |     print(count)\n   |           ^^^^^\n  declared    main.dusa:2:5  count: int\n  when false  main.dusa:3:8  if ready:\n  cause: When ready is false, count never gets a value.\n  help: Give count a value in an else branch or before the if.\n"
    );
    let place = |line, column, offset, end_column, end_offset| json!({"file":"main.dusa","start":{"line":line,"column":column,"offset":offset},"end":{"line":line,"column":end_column,"offset":end_offset}});
    assert_eq!(
        values[0],
        json!({"schema":1,"kind":"diagnostic","code":"M3105","severity":"error",
            "message":"Cannot read count before it has a value",
            "cause":"When ready is false, count never gets a value.",
            "span":place(5, 11, 79, 16, 84),
            "related":[{"label":"declared","span":place(2, 5, 26, 10, 31)},
                       {"label":"when false","span":place(3, 8, 44, 13, 49)}],
            "help":[{"message":"Give count a value in an else branch or before the if.","edits":[]}]})
    );
}

#[test]
fn a_value_in_the_other_arm_names_the_true_path() {
    let value = rejects(
        &function(
            "ready: bool",
            "‹declared|count›: int\nif ‹when true|ready›:\n    pass\nelse:\n    count = 1\nprint(«count»)",
        ),
        "M3105",
        &["declared", "when true"],
    );
    assert_eq!(
        value["cause"],
        "When ready is true, count never gets a value."
    );
}

#[test]
fn a_loop_that_may_not_run_leaves_the_variable_without_a_value() {
    for (head, mark) in [
        ("while ‹loop skipped|c›:", ""),
        ("for i in ‹loop skipped|0 to n›:", ""),
    ] {
        let value = rejects(
            &function(
                "c: bool, n: int",
                &format!("‹declared|x›: int\n{head}{mark}\n    x = 1\nprint(«x»)"),
            ),
            "M3105",
            &["declared", "loop skipped"],
        );
        says(
            &value,
            "Cannot read x before it has a value",
            "The loop may run zero times.",
            &["Give x a value before the loop."],
        );
    }
}

#[test]
fn a_declaration_without_a_value_is_named_alone() {
    let value = rejects(
        &function("", "‹declared|count›: int\nprint(«count»)"),
        "M3105",
        &["declared"],
    );
    says(
        &value,
        "Cannot read count before it has a value",
        "The declaration gives count a type but no value.",
        &["Assign a value to count before reading it."],
    );
}

#[test]
fn each_form_of_reading_a_variable_without_a_value_is_refused() {
    for (ty, using) in [
        ("int", "«x» += 1"),
        ("int", "y = «x»"),
        ("int", "_ = «x» + 1"),
        ("list[int]", "«x»[0] = 1"),
        ("list[int]", "«x»[0] += 1"),
        ("list[int]", "«x».append(1)"),
        ("list[int]", "_ = len(«x»)"),
        ("list[int]", "for v in «x»:\n    pass"),
        ("str", "y = «x»"),
        ("str", "_ = $\"{«x»}\""),
        ("int", "if «x» > 0:\n    pass"),
        ("int", "y = move «x»"),
        ("tuple[int, int]", "_ = «x»[0]"),
    ] {
        rejects(
            &function("", &format!("‹declared|x›: {ty}\n{using}")),
            "M3105",
            &["declared"],
        );
    }
}

#[test]
fn an_assignment_gives_the_value_and_does_not_read() {
    for lines in [
        "x: int\nx = 1\nprint(x)",
        "x: list[int]\nx = [1]\nx[0] = 2",
        "x: str\nx = \"a\"\ny = x\nprint(y)",
        "x: int\ny: int\nx, y = 1, 2\nprint(x + y)",
        "x: int",
    ] {
        passes(&function("", lines));
    }
}

#[test]
fn a_value_on_every_path_that_reaches_the_read_is_enough() {
    for lines in [
        "x: int\nif c:\n    x = 1\nelse:\n    x = 2\nprint(x)",
        "x: int\nif c:\n    x = 1\nelif n > 0:\n    x = 2\nelse:\n    x = 3\nprint(x)",
        "x: int\nif c:\n    x = 1\nelse:\n    return\nprint(x)",
        "x: int\nif c:\n    x = 1\nelse:\n    panic(\"no\")\nprint(x)",
        "x: int\nloop:\n    x = 1\n    break\nprint(x)",
        "x: int\nwhile c:\n    x = 1\n    print(x)",
        "x: int\nfor i in 0 to n:\n    if c:\n        x = i\n        print(x)",
    ] {
        passes(&function("c: bool, n: int", lines));
    }
    // The value of one pass is there in the next, but the first pass has none.
    messages(
        &function(
            "n: int",
            "x: int\nfor i in 0 to n:\n    if i > 0:\n        print(x)\n    x = i",
        ),
        &[("M3105", 5, "x")],
    );
}

#[test]
fn a_moved_variable_is_moved_and_not_without_a_value() {
    messages(
        &function("", "x: str\nx = \"a\"\ny = x\nprint(x)"),
        &[("M3101", 5, "x")],
    );
    messages(
        &function("c: bool", "x: str\nx = \"a\"\nif c:\n    y = x\nprint(x)"),
        &[("M3101", 6, "x")],
    );
}

#[test]
fn one_variable_gives_one_message() {
    messages(
        &function("", "x: int\nprint(x)\nprint(x)\ny = x"),
        &[("M3105", 3, "x")],
    );
    let (_, values) = report(&function("", "x: int\ny: int\nprint(x)\nprint(y)"), 2);
    for value in values {
        assert_eq!(value["code"], "M3105");
        assert_eq!(help(&value).len(), 1);
    }
}
