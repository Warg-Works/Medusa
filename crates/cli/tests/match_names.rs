//! M4.8.4: a name that `match` binds to an owner leaves the function out, until M6 decides
//! whether `match x` lends.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{marked, report};
use report::Source;

const DECLARED: &str = "record R:
    s: str
record N:
    i: int
fn load() -> list[int]:
    return [1]
";

/// A program with no message whose left-out places are exactly the «names», each with M6.
fn left(input: &str) {
    let program = marked(input);
    let source = program.source;
    let file = Source::new("main.dusa", source.as_str());
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    let codes: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    assert!(codes.is_empty(), "{codes:?} in\n{source}");
    let mut found: Vec<_> = checked
        .left_out()
        .iter()
        .map(|place| {
            (
                place.range.start as usize..place.range.end as usize,
                place.module,
            )
        })
        .collect();
    found.sort_by_key(|(range, _)| range.start);
    let mut marks = program.primary;
    marks.sort_by_key(|mark| mark.start);
    let said: Vec<_> = found
        .iter()
        .map(|(range, module)| (&source[range.clone()], *module))
        .collect();
    assert_eq!(found.len(), marks.len(), "{said:?} in\n{source}");
    for ((range, module), mark) in found.iter().zip(&marks) {
        assert!(
            range.start >= mark.start && range.end <= mark.end,
            "{said:?} in\n{source}"
        );
        assert_eq!(*module, "M6", "{said:?} in\n{source}");
    }
}

fn program(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// Subjects that move: the parameters of `f`, the lines in front and the expression.
const OWNERS: [(&str, &str, &str); 9] = [
    ("", "a = \"a\"", "a"),
    ("", "a = [1]", "a"),
    ("", "a = R(\"a\")", "a"),
    ("", "t = (\"a\", 1)", "t"),
    ("a: list[int]", "", "a"),
    ("", "a = R(\"a\")", "a.s"),
    ("", "", "load()"),
    ("", "", "\"a\" + \"b\""),
    ("c: bool", "a = \"a\"\nb = \"b\"", "a if c else b"),
];

#[test]
fn a_name_for_an_owner_leaves_the_function_out() {
    let mut cases = Cases::default();
    for (params, setup, subject) in OWNERS {
        let setup = if setup.is_empty() {
            String::new()
        } else {
            format!("{setup}\n")
        };
        for (form, lines) in [
            (
                "statement",
                format!("match {subject}:\n    case «m»:\n        pass"),
            ),
            (
                "statement with a guard",
                format!(
                    "match {subject}:\n    case «m» if True:\n        pass\n    case _:\n        pass"
                ),
            ),
            ("value", format!("x = match {subject}:\n    case «m» => 1")),
            (
                "value with a guard",
                format!("x = match {subject}:\n    case «m» if True => 1\n    case _ => 2"),
            ),
        ] {
            cases.case(format!("{subject}, {form}"), || {
                left(&program(params, &format!("{setup}{lines}")));
            });
        }
    }
    cases.case("the name is used", || {
        left(&program(
            "a: list[int]",
            "match a:\n    case «m»:\n        print(len(m))",
        ));
        left("fn f(n: list[int]) -> list[int]:\n    match n:\n        case «m»:\n            return m\n");
        left("fn f(a: list[int]):\n    match a:\n        case «m»:\n            m.append(1)\n");
        left("fn f():\n    a = [1]\n    b: list[int]\n    match a:\n        case «m»:\n            b = m\n    print(len(a))\n    print(len(b))\n");
    });
    cases.case("inside a loop and a branch", || {
        left(&program(
            "c: bool",
            "a = \"a\"\nif c:\n    match a:\n        case «m»:\n            pass",
        ));
        left(&program(
            "",
            "a = \"a\"\nfor i in 0 to 2:\n    match a:\n        case «m»:\n            pass",
        ));
    });
    cases.finish();
}

#[test]
fn literals_a_wildcard_and_a_name_for_a_copy_are_checked() {
    let mut cases = Cases::default();
    for (what, lines) in [
        (
            "literals over a text",
            "a = \"a\"\nmatch a:\n    case \"a\":\n        pass\n    case _:\n        pass",
        ),
        (
            "a wildcard over a list",
            "a = [1]\nmatch a:\n    case _:\n        pass",
        ),
        (
            "a name for a number",
            "n = 1\nmatch n:\n    case m:\n        print(m)",
        ),
        (
            "a name for a truth value",
            "n = True\nmatch n:\n    case m:\n        print(m)",
        ),
        (
            "a name for a tuple of numbers",
            "n = (1, 2)\nmatch n:\n    case m:\n        print(m[0])",
        ),
        (
            "a name for a record of numbers",
            "n = N(1)\nmatch n:\n    case m:\n        print(m.i)",
        ),
        (
            "a name in a value for a number",
            "n = 1\nx = match n:\n    case m => m + 1\nprint(x)",
        ),
        (
            "literals in a value",
            "a = \"a\"\nx = match a:\n    case \"a\" => 1\n    case _ => 2\nprint(x)",
        ),
    ] {
        cases.case(what, || {
            // The function is checked: a value that moved is still refused behind the match.
            left(&program("", lines));
            let source = program("", &format!("{lines}\nq = [1]\nr = q\nprint(len(q))"));
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3101", "{plain}\nin\n{source}");
        });
    }
    cases.finish();
}

const SINK: &str = "fn sink(x: list[int]):\n    match x:\n        case «m»:\n            pass\n";

#[test]
fn a_caller_that_hands_an_owner_to_it_is_left_out_too() {
    let mut cases = Cases::default();
    for call in ["sink(«a»)", "sink(x=«a»)", "sink(«a» if c else [2])"] {
        cases.case(call, || {
            left(&format!(
                "{SINK}fn top(c: bool):\n    a = [1]\n    {call}\n"
            ));
        });
    }
    cases.case("on and on", || {
        left(&format!(
            "fn top():\n    a = [1]\n    mid(«a»)\nfn mid(y: list[int]):\n    sink(«y»)\n{SINK}"
        ));
    });
    cases.case("the parameter that gives back what it got", || {
        left(
            "fn keep(n: list[int]) -> list[int]:\n    match n:\n        case «m»:\n            return m\nfn top():\n    a = [1]\n    b = keep(«a»)\n",
        );
    });
    cases.case("a value that is not lent needs no word", || {
        left(&format!("{SINK}fn top():\n    sink([1])\n"));
    });
    for word in ["read", "write"] {
        cases.case(format!("a written {word} says enough"), || {
            left(&format!(
                "fn sink({word} x: list[int]):\n    match x:\n        case «m»:\n            pass\nfn top():\n    a = [1]\n    sink(a)\n"
            ));
        });
    }
    cases.case("owned with move says enough", || {
        left("fn sink(owned x: list[int]):\n    match x:\n        case «m»:\n            pass\nfn top():\n    a = [1]\n    sink(move a)\n");
    });
    cases.finish();
}

#[test]
fn a_closure_that_does_it_takes_its_function_along() {
    let mut cases = Cases::default();
    cases.case("over its parameter", || {
        left("fn f():\n    g = fn (x: str) -> unit:\n        match x:\n            case «m»:\n                pass\n");
    });
    cases.case("over a captured value", || {
        left("fn f():\n    a = \"a\"\n    g = fn () -> int:\n        match a:\n            case «m»:\n                return len(m)\n    print(g())\n");
    });
    cases.case("as a value", || {
        left("fn f():\n    g = fn (x: list[int]) -> int:\n        v = match x:\n            case «m» => 1\n        return v\n");
    });
    cases.finish();
}
