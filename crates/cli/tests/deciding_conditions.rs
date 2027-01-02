//! M4.10.2: a message names the condition that decides, and no other one.
//! @spec FR-11, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{rejects, says};

const PARAMS: &str = "a: bool, b: bool, c: bool, other: bool, n: int";

fn program(lines: &str) -> String {
    let mut source = format!("fn f({PARAMS}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// Things that stand in a program and have nothing to do with `x`, each ending a line.
const UNRELATED: [&str; 5] = [
    "if other:\n    print(other)",
    "if other:\n    pass\nelif b:\n    pass\nelse:\n    pass",
    "while other:\n    print(n)",
    "for i in 0 to 3:\n    print(i)",
    "q = 1 if other else 2",
];

/// M3105 at the «use» with these related places.
fn no_value(lines: &str, labels: &[&str], cause: &str, help: &str) {
    let value = rejects(&program(lines), "M3105", labels);
    says(
        &value,
        "Cannot read x before it has a value",
        cause,
        &[help],
    );
}

fn without_else(lines: &str, label: &str, condition: &str, side: &str) {
    no_value(
        lines,
        &["declared", label],
        &format!("When {condition} is {side}, x never gets a value."),
        "Give x a value in an else branch or before the if.",
    );
}

#[test]
fn a_value_in_one_arm_names_the_condition_of_that_arm() {
    let mut cases = Cases::default();
    let forms = [
        (
            "‹declared|x›: str\nif ‹when false|c›:\n    x = \"x\"",
            "when false",
            "c",
            "false",
        ),
        (
            "‹declared|x›: str\nif ‹when true|c›:\n    pass\nelse:\n    x = \"x\"",
            "when true",
            "c",
            "true",
        ),
        (
            "‹declared|x›: str\nif a:\n    x = \"a\"\nelif ‹when false|b›:\n    x = \"b\"",
            "when false",
            "b",
            "false",
        ),
        (
            "‹declared|x›: str\nif ‹when false|a›:\n    x = \"a\"\nelif b:\n    pass",
            "when false",
            "a",
            "false",
        ),
        (
            "‹declared|x›: str\nif a:\n    if ‹when false|b›:\n        x = \"1\"\nelse:\n    x = \"2\"",
            "when false",
            "b",
            "false",
        ),
        (
            "‹declared|x›: str\nif a:\n    x = \"1\"\nelse:\n    if ‹when false|b›:\n        x = \"2\"",
            "when false",
            "b",
            "false",
        ),
        (
            "‹declared|x›: str\nif a:\n    x = \"1\"\nif ‹when false|b›:\n    x = \"2\"",
            "when false",
            "b",
            "false",
        ),
    ];
    for (lines, label, condition, side) in forms {
        cases.case(lines, || {
            without_else(&format!("{lines}\nprint(«x»)"), label, condition, side);
        });
        for other in UNRELATED {
            cases.case(format!("{lines} behind {other}"), || {
                without_else(
                    &format!("{lines}\n{other}\nprint(«x»)"),
                    label,
                    condition,
                    side,
                );
            });
            cases.case(format!("{lines} in front of {other}"), || {
                without_else(
                    &format!("{other}\n{lines}\nprint(«x»)"),
                    label,
                    condition,
                    side,
                );
            });
        }
    }
    cases.finish();
}

#[test]
fn a_value_in_a_loop_names_the_loop() {
    let mut cases = Cases::default();
    for head in ["while ‹loop skipped|c›:", "for i in ‹loop skipped|0 to n›:"] {
        let lines = format!("‹declared|x›: str\n{head}\n    x = \"x\"");
        let check = |lines: &str| {
            no_value(
                lines,
                &["declared", "loop skipped"],
                "The loop may run zero times.",
                "Give x a value before the loop.",
            );
        };
        cases.case(head, || check(&format!("{lines}\nprint(«x»)")));
        for other in UNRELATED {
            cases.case(format!("{head} behind {other}"), || {
                check(&format!("{lines}\n{other}\nprint(«x»)"));
            });
            cases.case(format!("{head} in front of {other}"), || {
                check(&format!("{other}\n{lines}\nprint(«x»)"));
            });
        }
    }
    cases.finish();
}

#[test]
fn without_a_condition_that_decides_only_the_declaration_is_named() {
    let mut cases = Cases::default();
    let check = |lines: &str| {
        no_value(
            lines,
            &["declared"],
            "The declaration gives x a type but no value.",
            "Assign a value to x before reading it.",
        );
    };
    for other in UNRELATED {
        cases.case(other, || {
            check(&format!("‹declared|x›: str\n{other}\nprint(«x»)"));
        });
    }
    cases.case("both arms do nothing with it", || {
        check("‹declared|x›: str\nif c:\n    pass\nelse:\n    print(c)\nprint(«x»)");
    });
    cases.finish();
}

const HELP: &str = "Give x a new value on every path.";

/// M3101 at the «use», which names the move and then the condition.
fn may_be_moved(lines: &str, side: &str, cause: &str) {
    let value = rejects(&program(lines), "M3101", &["moved", side]);
    assert_eq!(
        value["message"], "Cannot use x because it may have been moved",
        "{value}"
    );
    assert_eq!(value["cause"], cause, "{value}");
}

#[test]
fn a_move_on_one_path_names_its_condition() {
    let mut cases = Cases::default();
    for (lines, side) in [
        (
            "x = \"x\"\nif ‹when true|c›:\n    y = ‹moved|x›",
            "when true",
        ),
        (
            "x = \"x\"\nif ‹when false|c›:\n    pass\nelse:\n    y = ‹moved|x›",
            "when false",
        ),
        (
            "x = \"x\"\nif a:\n    pass\nelif ‹when true|b›:\n    y = ‹moved|x›",
            "when true",
        ),
        (
            "x = \"x\"\nif a:\n    if ‹when true|b›:\n        y = ‹moved|x›",
            "when true",
        ),
        (
            "x = \"x\"\nfor i in 0 to n:\n    if ‹when true|c›:\n        y = ‹moved|x›\n        break",
            "when true",
        ),
    ] {
        cases.case(lines, || {
            may_be_moved(
                &format!("{lines}\nprint(«x»)"),
                side,
                "This branch moves x.",
            );
        });
        for other in UNRELATED {
            cases.case(format!("{lines} behind {other}"), || {
                may_be_moved(
                    &format!("{lines}\n{other}\nprint(«x»)"),
                    side,
                    "This branch moves x.",
                );
            });
        }
    }
    cases.finish();
}

#[test]
fn a_move_on_every_path_names_the_condition_of_the_missing_new_value() {
    let mut cases = Cases::default();
    for (lines, side, cause) in [
        (
            "x = \"x\"\ny = ‹moved|x›\nif ‹when false|c›:\n    x = \"z\"",
            "when false",
            "When c is false, x gets no new value.",
        ),
        (
            "x = \"x\"\ny = ‹moved|x›\nif ‹when true|c›:\n    pass\nelse:\n    x = \"z\"",
            "when true",
            "When c is true, x gets no new value.",
        ),
        (
            "x = \"x\"\ny = ‹moved|x›\nif a:\n    x = \"1\"\nelif ‹when false|b›:\n    x = \"2\"",
            "when false",
            "When b is false, x gets no new value.",
        ),
        (
            "x = \"x\"\ny = ‹moved|x›\nif a:\n    x = \"1\"\nif ‹when false|b›:\n    x = \"2\"",
            "when false",
            "When b is false, x gets no new value.",
        ),
    ] {
        cases.case(lines, || {
            let value = rejects(
                &program(&format!("{lines}\nprint(«x»)")),
                "M3101",
                &["moved", side],
            );
            says(
                &value,
                "Cannot use x because it may have been moved",
                cause,
                &[HELP],
            );
        });
        for other in UNRELATED {
            cases.case(format!("{lines} behind {other}"), || {
                let value = rejects(
                    &program(&format!("{lines}\n{other}\nprint(«x»)")),
                    "M3101",
                    &["moved", side],
                );
                says(
                    &value,
                    "Cannot use x because it may have been moved",
                    cause,
                    &[HELP],
                );
            });
        }
    }
    cases.finish();
}

#[test]
fn a_move_without_a_condition_names_none() {
    let mut cases = Cases::default();
    for other in UNRELATED {
        cases.case(other, || {
            let value = rejects(
                &program(&format!("x = \"x\"\ny = ‹moved|x›\n{other}\nprint(«x»)")),
                "M3101",
                &["moved"],
            );
            assert_eq!(
                value["message"], "Cannot use x after it was moved",
                "{value}"
            );
        });
    }
    cases.finish();
}
