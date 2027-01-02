//! M4.8.1: a value that comes out of one of several arms keeps the place of each arm.
//! Each reader takes, changes or reads each arm on its own path.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{answer, help, messages, passes, report, span};
use report::Source;
use serde_json::Value;

const DECLARED: &str = "record P:
    n: str
    m: str
record R:
    s: str
record L:
    xs: list[str]
fn eat(owned s: str):
    pass
fn look(s: str):
    pass
fn keep(s: str) -> str:
    return s
fn bump(write xs: list[str]):
    pass
fn dup(copy i: int):
    pass
fn load() -> list[list[str]]:
    return [[\"a\"]]
fn make() -> L:
    return L([\"a\"])
";

/// The function `f` with these parameters and lines, behind the declarations.
fn program(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// Locals of each kind that the cases use, made in front of the lines.
const SETUP: &str = "a = \"a\"
b = \"b\"
d = \"d\"
p = P(\"a\", \"b\")
q = P(\"c\", \"d\")
t = (\"a\", \"b\")
u = (\"c\", \"d\")
xs = [\"a\"]
ys = [\"b\"]
";

fn local(lines: &str) -> String {
    program("c: bool, e: bool, n: int", &format!("{SETUP}{lines}"))
}

/// Exactly these messages, in the order of the output: code, first line and marked words.
fn each(source: &str, expected: &[(&str, &str, &str)]) -> Vec<Value> {
    let (plain, values) = report(source, expected.len());
    let found: Vec<_> = values
        .iter()
        .map(|value| {
            (
                value["code"].as_str().unwrap(),
                value["message"].as_str().unwrap(),
                &source[span(&value["span"])],
            )
        })
        .collect();
    assert_eq!(found, expected, "{plain}\nin\n{source}");
    values
}

/// The program ends with one use of a value that an arm took: M3101 at the «use».
fn gone(lines: &str) {
    let program = ownership::marked(&local(lines));
    let (plain, values) = report(&program.source, 1);
    assert_eq!(
        values[0]["code"], "M3101",
        "{plain}\nin\n{}",
        program.source
    );
    assert_eq!(
        span(&values[0]["span"]),
        program.primary[0],
        "{plain}\nin\n{}",
        program.source
    );
}

/// One M3108 at each «arm» in the order of the source, each with `move ` in front of it,
/// and the program with the edits has no message.
fn missing(input: &str, callee: &str) {
    let program = ownership::marked(input);
    let (plain, values) = report(&program.source, program.primary.len());
    let mut arms = program.primary.clone();
    arms.sort_by_key(|arm| arm.start);
    let mut edits = Vec::new();
    for (value, arm) in values.iter().zip(&arms) {
        assert_eq!(value["code"], "M3108", "{plain}\nin\n{}", program.source);
        assert_eq!(
            span(&value["span"]),
            *arm,
            "{plain}\nin\n{}",
            program.source
        );
        let name = &program.source[arm.clone()];
        assert_eq!(
            value["message"],
            format!("Cannot pass {name} to {callee} without move"),
            "{plain}"
        );
        let found: Vec<_> = value["help"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|help| help["edits"].as_array().unwrap())
            .collect();
        assert_eq!(found.len(), 1, "{plain}");
        assert_eq!(found[0]["text"], "move ", "{plain}");
        assert_eq!(span(&found[0]["span"]), arm.start..arm.start, "{plain}");
        edits.push(arm.start);
    }
    let mut fixed = program.source.clone();
    for at in edits.into_iter().rev() {
        fixed.insert_str(at, "move ");
    }
    report(&fixed, 0);
}

/// The two arms of `(a if c else b)` with this written rest, each with its own M3107.
fn both_lent(params: &str, lines: &str, whole: &str, places: [&str; 2], out_of: [&str; 2]) {
    let source = program(params, lines);
    let (plain, values) = report(&source, 2);
    for ((value, place), base) in values.iter().zip(places).zip(out_of) {
        assert_eq!(value["code"], "M3107", "{plain}\nin\n{source}");
        assert_eq!(
            value["message"],
            format!("Cannot move {place} out of {base}"),
            "{plain}\nin\n{source}"
        );
        assert_eq!(&source[span(&value["span"])], whole, "{plain}");
        assert!(
            help(value)
                .iter()
                .any(|line| line.contains(&format!("{whole}.copy()"))),
            "{plain}\nin\n{source}"
        );
    }
}

/// The owners that the end of the function `f` lists, as `name` or `name?` for a maybe.
fn left_at_end(source: &str) -> Vec<String> {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.is_empty(), "{codes:?} in\n{source}");
    assert!(checked.left_out().is_empty(), "left out in\n{source}");
    let from = source.find("fn f(").unwrap() as u32;
    let last = checked
        .exits()
        .into_iter()
        .filter(|exit| exit.range.start >= from)
        .max_by_key(|exit| exit.range.start)
        .expect("an exit");
    last.owners
        .into_iter()
        .map(|(_, place, state)| {
            let mark = if state == "maybe" { "?" } else { "" };
            format!("{place}{mark}")
        })
        .collect()
}

/// The access of the parameter that is marked with «».
fn access(marked: &str) -> Option<&'static str> {
    let program = ownership::marked(marked);
    let file = Source::new("main.dusa", program.source.as_str());
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "{}", program.source);
    let checked = check::check(&file, &parsed);
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.is_empty(), "{codes:?} in {}", program.source);
    checked.parameter_access(program.primary[0].start as u32)
}

/// No message, and functions are left out at exactly these lines.
fn left_out_at(source: &str, lines: &[usize]) {
    let (messages, mut left) = answer(source);
    assert!(messages.is_empty(), "{messages:?} in\n{source}");
    left.sort_unstable();
    assert_eq!(left, lines, "in\n{source}");
}

#[test]
fn a_match_value_takes_the_value_of_each_arm() {
    let mut cases = Cases::default();
    for (lines, name) in [
        (
            "x = match n:\n    case 1 => a\n    case _ => b\nprint(x)\nprint(«a»)",
            "first arm",
        ),
        (
            "x = match n:\n    case 1 => a\n    case _ => b\nprint(x)\nprint(«b»)",
            "second arm",
        ),
        (
            "x: str = match n:\n    case 1 => a\n    case _ => \"z\"\nprint(«a»)",
            "written type and a fresh arm",
        ),
        (
            "x = match n:\n    case 1 => (a)\n    case _ => ((b))\nprint(«b»)",
            "parentheses",
        ),
        (
            "x = match n:\n    case 1 => a if c else b\n    case _ => d\nprint(«b»)",
            "a conditional in an arm",
        ),
        (
            "x = match n:\n    case 1 => (a if c else b) if e else \"z\"\n    case _ => d\nprint(«a»)",
            "a conditional in a conditional in an arm",
        ),
        (
            "x = match n:\n    case 1 => p.n\n    case _ => q.n\nprint(«p.n»)",
            "a field in an arm",
        ),
        (
            "x = match n:\n    case 1 => t[0]\n    case _ => b\nprint(«t[0]»)",
            "a tuple part in an arm",
        ),
        (
            "x = match n:\n    case 1 => move a\n    case _ => b\nprint(«a»)",
            "move in an arm",
        ),
    ] {
        cases.case(name, || gone(lines));
    }
    cases.case("the other parts stay", || {
        passes(&local(
            "x = match n:\n    case 1 => p.n\n    case _ => t[0]\nprint(p.m)\nprint(t[1])\nprint(q.n)\nprint(x)",
        ));
    });
    cases.case("what the end of the function lists", || {
        let source = program(
            "n: int",
            "a = \"a\"\nb = \"b\"\nx = match n:\n    case 1 => a\n    case _ => b\nprint(x)",
        );
        assert_eq!(left_at_end(&source), ["x", "b?", "a?"]);
    });
    cases.case("return takes each arm of a parameter", || {
        for name in ["«a»: str, b: str", "a: str, «b»: str"] {
            let source = format!(
                "fn f(n: int, {name}) -> str:\n    return match n:\n        case 1 => a\n        case _ => b\n"
            );
            assert_eq!(access(&source), Some("owned"), "{source}");
        }
    });
    cases.case("a read parameter in an arm", || {
        let source = program(
            "n: int, read a: str",
            "x = match n:\n    case 1 => a\n    case _ => \"z\"\nprint(x)",
        );
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{source}");
        assert_eq!(values[0]["message"], "Cannot move parameter a", "{plain}");
    });
    cases.finish();
}

#[test]
fn each_taking_reader_takes_each_arm() {
    let mut cases = Cases::default();
    for take in [
        "x = a if c else b",
        "x = (a if c else b)",
        "x = (a if c else d) if e else b",
        "x = a if c else (b if e else d)",
        "x = [a if c else b]",
        "x = (a if c else b, 1)",
        "x = {\"k\": a if c else b}",
        "x = {a if c else b: 1}",
        "_ = a if c else b",
        "x = move (a if c else b)",
        "drop(a if c else b)",
        "all: list[str] = []\nall.append(a if c else b)",
        "all: list[str] = []\nall.insert(0, (a if c else b))",
        "m: dict[str, str] = {}\nm[\"k\"] = a if c else b",
        "m: dict[str, list[int]] = {}\nm[a if c else b] = []",
        "x = loop:\n    break a if c else b",
    ] {
        for name in ["a", "b"] {
            cases.case(format!("{take} then {name}"), || {
                gone(&format!("{take}\nprint(«{name}»)"));
            });
        }
    }
    cases.case("unpacking", || {
        for name in ["a", "b", "d"] {
            gone(&format!(
                "x, y = (a, b) if c else (d, \"z\")\nprint(«{name}»)"
            ));
        }
    });
    cases.case("unpacking two tuples takes the parts of both", || {
        for place in ["t[0]", "t[1]", "u[0]", "u[1]"] {
            gone(&format!("x, y = t if c else u\nprint(«{place}»)"));
        }
    });
    cases.case("the key of an in place change is only read", || {
        passes(&local(
            "m: dict[str, int] = {}\nm[a if c else b] += 1\nprint(a)\nprint(b)",
        ));
    });
    cases.case("numbers stay", || {
        passes(&local(
            "i = 1\nj = 2\nx = i if c else j\nprint(i)\nprint(j)",
        ));
    });
    cases.case("return takes each arm of a parameter", || {
        for name in ["«a»: str, b: str", "a: str, «b»: str"] {
            let source = format!("fn f(c: bool, {name}) -> str:\n    return a if c else b\n");
            assert_eq!(access(&source), Some("owned"), "{source}");
        }
    });
    cases.finish();
}

#[test]
fn a_part_of_a_conditional_value_is_a_part_of_each_arm() {
    let mut cases = Cases::default();
    for (take, left, gone_places) in [
        ("x = (p if c else q).n", ["p.m", "q.m"], ["p.n", "q.n"]),
        ("x = (p if c else q).m", ["p.n", "q.n"], ["p.m", "q.m"]),
        ("x = (t if c else u)[0]", ["t[1]", "u[1]"], ["t[0]", "u[0]"]),
        (
            "x = (t if c else u)[-1]",
            ["t[0]", "u[0]"],
            ["t[1]", "u[1]"],
        ),
        ("x = ((p if c else q)).n", ["p.m", "q.m"], ["p.n", "q.n"]),
    ] {
        cases.case(format!("{take} keeps the rest"), || {
            passes(&local(&format!(
                "{take}\nprint({})\nprint({})\nprint(x)",
                left[0], left[1]
            )));
        });
        for place in gone_places {
            cases.case(format!("{take} then {place}"), || {
                gone(&format!("{take}\nprint(«{place}»)"));
            });
        }
    }
    cases.case("the whole is not there", || {
        gone("x = (p if c else q).n\ny = «p»");
        gone("x = (p if c else q).n\ny = «q»");
    });
    cases.case("a fresh arm hides nothing", || {
        gone("x = (P(\"1\", \"2\") if c else q).n\nprint(«q.n»)");
        gone("x = (q if c else P(\"1\", \"2\")).n\nprint(«q.n»)");
        passes(&local(
            "x = (P(\"1\", \"2\") if c else P(\"3\", \"4\")).n\nprint(x)",
        ));
    });
    for (params, lines, whole, places, bases) in [
        (
            "c: bool, a: P, b: P",
            "x = (a if c else b).n",
            "(a if c else b).n",
            ["a.n", "b.n"],
            ["parameter a", "parameter b"],
        ),
        (
            "c: bool, read a: P, read b: P",
            "all = [(a if c else b).m]",
            "(a if c else b).m",
            ["a.m", "b.m"],
            ["parameter a", "parameter b"],
        ),
        (
            "c: bool, a: list[str], b: list[str]",
            "x = (a if c else b)[0]",
            "(a if c else b)[0]",
            ["a[0]", "b[0]"],
            ["a", "b"],
        ),
        (
            "c: bool, n: int, a: list[str], b: list[str]",
            "x = (a if c else b)[n]",
            "(a if c else b)[n]",
            ["a[n]", "b[n]"],
            ["a", "b"],
        ),
    ] {
        cases.case(lines, || both_lent(params, lines, whole, places, bases));
    }
    cases.case("return of a field of two parameters", || {
        let source =
            format!("{DECLARED}fn f(c: bool, a: P, b: P) -> str:\n    return (a if c else b).n\n");
        let (plain, values) = report(&source, 2);
        for (value, name) in values.iter().zip(["a", "b"]) {
            assert_eq!(value["code"], "M3107", "{plain}");
            assert_eq!(
                value["message"],
                format!("Cannot move {name}.n out of parameter {name}"),
                "{plain}"
            );
            assert_eq!(
                &source[span(&value["span"])],
                "(a if c else b).n",
                "{plain}"
            );
        }
    });
    cases.case("one fresh arm, one message", || {
        let source = program("c: bool, b: P", "x = (P(\"1\", \"2\") if c else b).n");
        each(
            &source,
            &[(
                "M3107",
                "Cannot move b.n out of parameter b",
                "(P(\"1\", \"2\") if c else b).n",
            )],
        );
    });
    cases.case("elements of local lists", || {
        let source = local("x = (xs if c else ys)[0]\nprint(xs)\nprint(ys)\nprint(x)");
        each(
            &source,
            &[
                (
                    "M3107",
                    "Cannot move xs[0] out of xs",
                    "(xs if c else ys)[0]",
                ),
                (
                    "M3107",
                    "Cannot move ys[0] out of ys",
                    "(xs if c else ys)[0]",
                ),
            ],
        );
        passes(&local(
            "x = (xs if c else ys)[0].copy()\nprint(xs)\nprint(x)",
        ));
        passes(&local("print((xs if c else ys)[0])\nprint(xs)"));
    });
    cases.finish();
}

#[test]
fn a_slice_and_a_reading_method_read_each_arm() {
    let mut cases = Cases::default();
    cases.case("they leave both", || {
        passes(&local(
            "s = (xs if c else ys)[0 to 1]\nprint(len(s))\nprint(xs)\nprint(ys)",
        ));
        passes(&local(
            "x = (a if c else b).upper()\nprint(a)\nprint(b)\nprint(x)",
        ));
        passes(&local(
            "x = (xs if c else ys).copy()\nprint(xs)\nprint(ys)\nprint(x)",
        ));
        passes(&local("print($\"{a if c else b}\")\nprint(a)\nprint(b)"));
        passes(&local("print(len(a if c else b))\nprint(a)\nprint(b)"));
    });
    for read in [
        "s = (xs if c else ys)[0 to 1]",
        "x = (xs if c else ys).copy()",
        "x = (xs if c else ys).is_empty()",
        "x = (xs if c else ys)[0].copy()",
        "x = len(xs if c else ys)",
        "x = $\"{xs if c else ys}\"",
        "x = \"a\" in (xs if c else ys)",
    ] {
        for name in ["xs", "ys"] {
            cases.case(format!("{name} is gone before {read}"), || {
                let source = local(&format!("m = {name}\n{read}"));
                let (plain, values) = report(&source, 1);
                assert_eq!(values[0]["code"], "M3101", "{plain}\nin\n{source}");
                assert_eq!(
                    values[0]["message"],
                    format!("Cannot use {name} after it was moved"),
                    "{plain}"
                );
                let from = source.find(read).unwrap();
                let place = span(&values[0]["span"]);
                assert!(
                    place.start >= from && place.end <= from + read.len(),
                    "{plain}"
                );
            });
        }
    }
    cases.finish();
}

/// One M3106 for each of these parameters, in this order.
fn refused(params: &str, lines: &str, names: &[&str]) {
    let source = program(params, lines);
    let (plain, values) = report(&source, names.len());
    for (value, name) in values.iter().zip(names) {
        assert_eq!(value["code"], "M3106", "{plain}\nin\n{source}");
        assert_eq!(
            value["message"],
            format!("Cannot change parameter {name}"),
            "{plain}\nin\n{source}"
        );
        // The arm that is refused, or the whole receiver.
        let words = &source[span(&value["span"])];
        assert!(
            [*name, "a if c else b", "(a if c else b)"].contains(&words)
                || words.starts_with("(a if c else b)."),
            "{words} is marked: {plain}"
        );
    }
}

#[test]
fn a_change_needs_the_permission_of_each_arm() {
    let mut cases = Cases::default();
    for change in [
        "(a if c else b).append(\"s\")",
        "_ = (a if c else b).pop()",
        "(a if c else b).clear()",
        "bump(a if c else b)",
        "bump((a if c else b))",
    ] {
        cases.case(format!("{change} on two parameters"), || {
            refused("c: bool, a: list[str], b: list[str]", change, &["a", "b"]);
        });
        cases.case(format!("{change} with one that allows it"), || {
            refused("c: bool, write a: list[str], b: list[str]", change, &["b"]);
            refused("c: bool, a: list[str], owned b: list[str]", change, &["a"]);
        });
        cases.case(format!("{change} where both allow it"), || {
            passes(&program(
                "c: bool, write a: list[str], owned b: list[str]",
                change,
            ));
            passes(&program(
                "c: bool",
                &format!("a = [\"a\"]\nb = [\"b\"]\n{change}\nprint(a)\nprint(b)"),
            ));
        });
        cases.case(format!("{change} after a move"), || {
            let source = program(
                "c: bool",
                &format!("a = [\"a\"]\nb = [\"b\"]\nm = a\n{change}"),
            );
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3101", "{plain}\nin\n{source}");
        });
    }
    cases.case("a part of each arm is changed", || {
        refused(
            "c: bool, a: L, b: L",
            "(a if c else b).xs.append(\"s\")",
            &["a", "b"],
        );
        passes(&program(
            "c: bool, write a: L, write b: L",
            "(a if c else b).xs.append(\"s\")",
        ));
    });
    cases.finish();
}

#[test]
fn each_arm_that_is_handed_over_says_move() {
    let mut cases = Cases::default();
    for call in [
        "eat(«a» if c else «b»)",
        "eat((«a» if c else «b»))",
        "eat(s=«a» if c else «b»)",
        "eat(\n    «a» if c else «b»\n)",
        "eat((«a» if c else «b») if e else «d»)",
        "eat(«a» if c else («b» if e else «d»))",
        "eat(move a if c else «b»)",
        "eat(«a» if c else move b)",
        "eat(«a» if c else \"z\")",
        "eat(\"z\" if c else «a»)",
    ] {
        cases.case(call, || missing(&local(call), "eat"));
    }
    cases.case("a constructor", || {
        missing(&local("x = R(«a» if c else «b»)"), "R");
    });
    cases.case("a closure with a written type", || {
        missing(
            &local("g = fn (owned s: str) -> unit:\n    pass\ng(«a» if c else «b»)"),
            "g",
        );
    });
    cases.case("owned by its body", || {
        missing(&local("x = keep(«a» if c else «b»)"), "keep");
        missing(&local("x = keep(move a if c else «b»)"), "keep");
        let source = local("x = keep(a if c else b)");
        let (plain, values) = report(&source, 2);
        for value in &values {
            let labels: Vec<_> = value["related"]
                .as_array()
                .unwrap()
                .iter()
                .map(|place| place["label"].as_str().unwrap())
                .collect();
            assert_eq!(labels, ["parameter", "takes ownership"], "{plain}");
        }
    });
    cases.case("parameters without a word hand their arms over", || {
        missing(
            &program("c: bool, a: str, b: str", "eat(«a» if c else «b»)"),
            "eat",
        );
    });
    for call in [
        "eat(move (a if c else b))",
        "eat(move a if c else move b)",
        "x = keep(move (a if c else b))",
        "x = keep(move a if c else move b)",
        "x = R(move (a if c else b))",
    ] {
        cases.case(format!("{call} passes"), || {
            passes(&local(call));
            gone(&format!("{call}\nprint(«a»)"));
            gone(&format!("{call}\nprint(«b»)"));
        });
    }
    cases.case("what needs no word", || {
        passes(&local("look(a if c else b)\nprint(a)\nprint(b)"));
        passes(&local("eat(\"y\" if c else \"z\")\nprint(a)"));
        passes(&local(
            "eat(a.copy() if c else b.upper())\nprint(a)\nprint(b)",
        ));
        passes(&local("i = 1\nj = 2\ndup(i if c else j)\nprint(i)"));
        passes(&program("c: bool, a: str, b: str", "look(a if c else b)"));
    });
    cases.finish();
}

#[test]
fn a_function_that_is_left_out_takes_its_callers_along() {
    let mut cases = Cases::default();
    const SINK: &str = "fn sink(x: str):\n    defer print(x)\n";
    for (call, lines) in [
        ("sink(a if c else b)", vec![2, 6]),
        ("sink(a if c else \"z\")", vec![2, 6]),
        ("sink(\"z\" if c else b)", vec![2, 6]),
        ("sink(\"y\" if c else \"z\")", vec![2]),
    ] {
        cases.case(call, || {
            let source =
                format!("{SINK}fn f(c: bool):\n    a = \"a\"\n    b = \"b\"\n    {call}\n");
            left_out_at(&source, &lines);
        });
    }
    cases.finish();
}

#[test]
fn a_loop_over_several_arms_lends_unless_each_arm_is_given() {
    let mut cases = Cases::default();
    const ARMS: &str = "c: bool, a: list[str], b: list[str]";
    for (params, setup) in [(ARMS, ""), ("c: bool", "a = [\"a\"]\nb = [\"b\"]\n")] {
        cases.case(format!("for lends {params}"), || {
            let source = program(
                params,
                &format!("{setup}for x in a if c else b:\n    y = x"),
            );
            let values = each(&source, &[("M3107", "Cannot move x out of a", "x")]);
            let labels: Vec<_> = values[0]["related"]
                .as_array()
                .unwrap()
                .iter()
                .map(|place| place["label"].as_str().unwrap())
                .collect();
            assert_eq!(labels, ["loop variable", "iterable"]);
        });
    }
    for (head, lender) in [
        ("for x in (a if c else b):", "a"),
        ("for x in move a if c else b:", "b"),
        ("for x in a if c else move b:", "a"),
        ("for x in a if c else [\"z\"]:", "a"),
        ("for x in [\"z\"] if c else b:", "b"),
    ] {
        cases.case(head, || {
            let source = program(
                "c: bool",
                &format!("a = [\"a\"]\nb = [\"b\"]\n{head}\n    y = x"),
            );
            each(
                &source,
                &[("M3107", &format!("Cannot move x out of {lender}"), "x")],
            );
        });
    }
    for comprehension in [
        "_ = [x for x in (a if c else b)]",
        "_ = [x for n in 0 to 2 for x in (a if c else b)]",
        "_ = [y for x in (a if c else b) for y in [x]]",
    ] {
        cases.case(comprehension, || {
            let source = program(ARMS, comprehension);
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{source}");
            assert_eq!(values[0]["message"], "Cannot move x out of a", "{plain}");
        });
    }
    for head in [
        "for x in (move a if c else move b):",
        "for x in move (a if c else b):",
        "for x in move a if c else [\"z\"]:",
        "for x in [\"y\"] if c else [\"z\"]:",
    ] {
        cases.case(format!("{head} hands over"), || {
            passes(&program(
                "c: bool",
                &format!("a = [\"a\"]\nb = [\"b\"]\n{head}\n    y = x"),
            ));
        });
    }
    cases.case("reading leaves both", || {
        passes(&program(
            ARMS,
            "for x in a if c else b:\n    print(x)\nprint(a)",
        ));
        passes(&program(
            "c: bool",
            "a = [\"a\"]\nb = [\"b\"]\nfor x in a if c else b:\n    print(x)\nprint(a)\nprint(b)",
        ));
    });
    cases.case("a change needs the permission of every arm", || {
        for (params, refused) in [
            ("c: bool, write a: list[list[int]], b: list[list[int]]", "b"),
            ("c: bool, a: list[list[int]], write b: list[list[int]]", "a"),
        ] {
            let source = program(params, "for row in a if c else b:\n    row.append(1)");
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3106", "{plain}\nin\n{source}");
            assert_eq!(
                values[0]["message"],
                format!("Cannot change {refused} through row"),
                "{plain}"
            );
        }
        passes(&program(
            "c: bool, write a: list[list[int]], write b: list[list[int]]",
            "for row in a if c else b:\n    row.append(1)",
        ));
        passes(&program(
            "c: bool",
            "a = [[1]]\nb = [[2]]\nfor row in a if c else b:\n    row.append(1)\nprint(a)",
        ));
    });
    cases.finish();
}

#[test]
fn an_element_of_a_fresh_collection_is_lent() {
    let mut cases = Cases::default();
    cases.case("for over an indexed part", || {
        let source = program("", "for x in load()[0]:\n    y = x");
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{source}");
        assert_eq!(&source[span(&values[0]["span"])], "x", "{plain}");
    });
    cases.case("a clause over an indexed part", || {
        let source = program("", "_ = [x for x in load()[0]]");
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{source}");
    });
    cases.case("an arm that is such a part lends", || {
        let source = program(
            "c: bool",
            "a = [\"a\"]\nfor x in load()[0] if c else move a:\n    y = x",
        );
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{source}");
    });
    for head in [
        "for x in load():",
        "for x in make().xs:",
        "for x in (load() if c else load()):",
        "for x in (make().xs if c else [\"z\"]):",
    ] {
        cases.case(format!("{head} hands over"), || {
            passes(&program("c: bool", &format!("{head}\n    y = x")));
        });
    }
    cases.case("reading it needs nothing", || {
        passes(&program("", "for x in load()[0]:\n    print(x)"));
        passes(&program("", "for x in load()[0]:\n    y = x.copy()"));
    });
    cases.finish();
}

#[test]
fn the_largest_of_several_arms_is_lent() {
    let mut cases = Cases::default();
    for call in [
        "best = max(a if c else b)",
        "best = min(a if c else b)",
        "best = max(a if c else [\"z\"])",
    ] {
        cases.case(call, || {
            let source = program("c: bool, a: list[str], b: list[str]", call);
            let (messages, left) = answer(&source);
            assert!(
                !messages.is_empty() && left.is_empty(),
                "{messages:?} {left:?}"
            );
            assert!(
                messages.iter().all(|(code, ..)| *code == "M3107"),
                "{messages:?} in\n{source}"
            );
        });
    }
    cases.case("a copy of it is free", || {
        passes(&local(
            "best = max(xs if c else ys).copy()\nprint(xs)\nprint(ys)\nprint(best)",
        ));
    });
    cases.case("one arm that is the largest", || {
        let source = local("best = a if c else max(xs)\nprint(xs)");
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{source}");
        assert_eq!(&source[span(&values[0]["span"])], "max(xs)", "{plain}");
        gone("best = a if c else max(xs).copy()\nprint(«a»)");
    });
    cases.case("two candidates with arms", || {
        let source = local("best = max(a if c else b, d)");
        let (messages, left) = answer(&source);
        assert!(
            !messages.is_empty() && left.is_empty(),
            "{messages:?} {left:?}"
        );
        assert!(
            messages.iter().all(|(code, ..)| *code == "M3107"),
            "{messages:?} in\n{source}"
        );
        passes(&local(
            "best = max(a if c else b, d).copy()\nprint(a)\nprint(b)\nprint(d)",
        ));
    });
    cases.finish();
}

#[test]
fn a_captured_value_with_arms_is_read_where_the_closure_stands() {
    let mut cases = Cases::default();
    const HEAD: &str = "g = fn () -> int:\n    return len(a if c else b)";
    cases.case("both are read", || {
        passes(&local(&format!("{HEAD}\nprint(g())\nprint(a)\nprint(b)")));
    });
    for name in ["a", "b"] {
        cases.case(format!("{name} is gone"), || {
            let source = local(&format!("m = {name}\n{HEAD}\nprint(g())"));
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3101", "{plain}\nin\n{source}");
        });
    }
    cases.case("taking or changing an arm leaves the function out", || {
        for body in [
            "x = a if c else b",
            "eat(move (a if c else b))",
            "(xs if c else ys).append(\"s\")",
            "x = (p if c else q).n",
        ] {
            let source = local(&format!("g = fn () -> unit:\n    {body}\ng()"));
            let (messages, left) = answer(&source);
            assert!(messages.is_empty(), "{messages:?} in\n{source}");
            assert_eq!(left.len(), 1, "{left:?} in\n{source}");
        }
    });
    cases.finish();
}

#[test]
fn a_read_parameter_in_an_arm_is_refused_where_it_stands() {
    // The arm that comes first in the source is named first.
    messages(
        &program(
            "n: int, read a: str, read b: str",
            "x = match n:\n    case 1 => b\n    case _ => a\nprint(x)",
        ),
        &[("M3107", 24, "b"), ("M3107", 25, "a")],
    );
}
