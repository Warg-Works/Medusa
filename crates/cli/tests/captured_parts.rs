//! M4.8.3: a closure holds every part that it uses. Each one is read where the closure
//! stands, and the body of a closure that no path reaches says nothing.
//! @spec FR-11, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{passes, report, span};

const DECLARED: &str = "record P:
    x: str
    y: str
record Q:
    p: P
    n: str
fn look(p: P) -> int:
    return 1
fn see(q: Q) -> int:
    return 1
";

/// The function `f` with these lines, behind the declarations.
fn program(lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f(c: bool):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// A closure `g` that returns what this expression counts, called behind it.
fn closure(expression: &str) -> String {
    format!("g = fn () -> int:\n    return {expression}\nprint(g())")
}

/// One M3101 at the «use».
fn gone(lines: &str) {
    let program = ownership::marked(&program(lines));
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

const T: &str = "t = (\"a\", \"b\")";
const RECORD: &str = "p = P(\"a\", \"b\")";
const DEEP: &str = "q = Q(P(\"a\", \"b\"), \"n\")";

#[test]
fn each_part_that_the_body_uses_must_be_there() {
    let mut cases = Cases::default();
    for (setup, take, body) in [
        (T, "b = t[1]", "len(t[0]) + len(«t[1]»)"),
        (T, "b = t[1]", "len(«t[1]») + len(t[0])"),
        (T, "b = t[0]", "len(t[1]) + len(«t[0]»)"),
        (RECORD, "b = p.y", "len(p.x) + len(«p.y»)"),
        (RECORD, "b = p.y", "len(«p.y») + len(p.x)"),
        (RECORD, "b = p.x", "len(p.y) + len(«p.x»)"),
        (DEEP, "b = q.p.y", "len(q.n) + len(q.p.x) + len(«q.p.y»)"),
        (DEEP, "b = q.p.y", "len(q.p.x) + len(«q.p.y») + len(q.n)"),
        (DEEP, "b = q.n", "len(q.p.x) + len(q.p.y) + len(«q.n»)"),
        // A part first and then the whole, and the other way round.
        (RECORD, "b = p.y", "len(p.x) + look(«p»)"),
        (RECORD, "b = p.y", "look(«p») + len(p.x)"),
        (DEEP, "b = q.p.y", "len(q.n) + see(«q»)"),
        (DEEP, "b = q.p.y", "see(«q») + len(q.n)"),
        (DEEP, "b = q.p.y", "len(q.p.x) + look(«q.p»)"),
        // The same part twice is one message.
        (RECORD, "b = p.y", "len(«p.y») + len(p.y)"),
    ] {
        let plain = body.replace(['«', '»'], "");
        cases.case(format!("{take}, then {plain}"), || {
            gone(&format!("{setup}\n{take}\n{}", closure(body)));
        });
    }
    cases.finish();
}

#[test]
fn a_closure_in_a_closure_holds_them_too() {
    let mut cases = Cases::default();
    for (setup, take, body) in [
        (T, "b = t[1]", "len(t[0]) + len(«t[1]»)"),
        (RECORD, "b = p.y", "len(p.x) + len(«p.y»)"),
        (RECORD, "b = p.y", "len(p.x) + look(«p»)"),
    ] {
        cases.case(body, || {
            gone(&format!(
                "{setup}\n{take}\ng = fn () -> int:\n    h = fn () -> int:\n        return {body}\n    return h()\nprint(g())"
            ));
        });
        cases.case(format!("{body}, one part in each closure"), || {
            let (outer, inner) = body.split_once(" + ").unwrap();
            gone(&format!(
                "{setup}\n{take}\ng = fn () -> int:\n    u = {outer}\n    h = fn () -> int:\n        return {inner}\n    return u + h()\nprint(g())"
            ));
        });
    }
    cases.finish();
}

#[test]
fn a_part_that_the_body_does_not_use_may_be_missing() {
    let mut cases = Cases::default();
    for (setup, take, body) in [
        (T, "b = t[1]", "len(t[0])"),
        (T, "b = t[0]", "len(t[1]) + len(t[1])"),
        (RECORD, "b = p.y", "len(p.x)"),
        (DEEP, "b = q.p.y", "len(q.p.x) + len(q.n)"),
        (DEEP, "b = q.p", "len(q.n)"),
    ] {
        cases.case(format!("{take}, then {body}"), || {
            passes(&program(&format!("{setup}\n{take}\n{}", closure(body))));
        });
    }
    cases.case("a part that is back", || {
        passes(&program(&format!(
            "{RECORD}\nb = p.y\np.y = \"c\"\n{}",
            closure("len(p.x) + len(p.y) + look(p)")
        )));
        passes(&program(&format!(
            "{T}\nb = t[1]\nt[1] = \"c\"\n{}",
            closure("len(t[0]) + len(t[1])")
        )));
    });
    cases.case("nothing is missing", || {
        passes(&program(&format!(
            "{DEEP}\n{}",
            closure("len(q.p.x) + len(q.p.y) + len(q.n) + see(q) + look(q.p)")
        )));
    });
    cases.finish();
}

#[test]
fn a_part_that_is_missing_on_one_path_is_missing() {
    let mut cases = Cases::default();
    for (setup, take, body) in [
        (T, "b = t[1]", "len(t[0]) + len(«t[1]»)"),
        (RECORD, "b = p.y", "len(p.x) + len(«p.y»)"),
    ] {
        cases.case(body, || {
            gone(&format!("{setup}\nif c:\n    {take}\n{}", closure(body)));
        });
    }
    cases.case("a value that never was", || {
        let source =
            program("x: str\nt = (\"a\", \"b\")\ng = fn () -> int:\n    return len(t[0]) + len(x)");
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3105", "{plain}\nin\n{source}");
    });
    cases.finish();
}

/// Closures whose bodies are wrong, each with the code that the body gets when it can run.
const WRONG: [(&str, &str); 4] = [
    (
        "g = fn (owned x: str) -> str:\n    y = x\n    return x",
        "M3101",
    ),
    ("g = fn (xs: list[int]) -> unit:\n    xs.append(1)", "M3106"),
    ("g = fn (xs: list[str]) -> unit:\n    y = xs[0]", "M3107"),
    (
        "g = fn (owned x: str) -> unit:\n    h = fn () -> int:\n        return 1\n    y = x\n    print(x)",
        "M3101",
    ),
];

fn indented(lines: &str) -> String {
    lines
        .lines()
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_closure_that_no_path_reaches_says_nothing() {
    let mut cases = Cases::default();
    for (body, _) in WRONG {
        let shape = indented(body);
        for lines in [
            format!("return\n{body}"),
            format!("panic(\"no\")\n{body}"),
            format!("for i in 0 to 2:\n    break\n{shape}"),
            format!("for i in 0 to 2:\n    continue\n{shape}"),
            format!("if c:\n    return\nelse:\n    return\n{body}"),
        ] {
            cases.case(lines.clone(), || passes(&program(&lines)));
        }
    }
    cases.finish();
}

#[test]
fn the_same_closure_on_a_path_that_runs_still_says_it() {
    let mut cases = Cases::default();
    for (body, code) in WRONG {
        let shape = indented(body);
        for lines in [
            body.to_owned(),
            format!("if c:\n    return\n{body}"),
            format!("if c:\n{shape}\n    return"),
            format!("for i in 0 to 2:\n    if c:\n        break\n{shape}"),
        ] {
            cases.case(lines.clone(), || {
                let source = program(&lines);
                let (plain, values) = report(&source, 1);
                assert_eq!(values[0]["code"], code, "{plain}\nin\n{source}");
            });
        }
    }
    cases.finish();
}
