//! M4.9.1: an argument is judged by what the parameter does with it. First whether it can be
//! given at all, then whether `move` is there.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{answer, help, passes, report, span};
use report::Source;
use serde_json::Value;

const DECLARED: &str = "record P:
    a: str
record R:
    name: str
component C:
    name: str = \"a\"
    fn drop():
        pass
T = \"a\"
fn eat(owned s: str):
    pass
fn keep(s: str) -> str:
    return s
fn look(s: str):
    pass
fn load() -> list[str]:
    return [\"a\"]
";

/// The parameters of `f`, the lines in front and the argument that cannot be given.
struct Refused {
    params: &'static str,
    setup: &'static str,
    argument: &'static str,
    /// The loop that the line stands in.
    head: &'static str,
}

const fn given(params: &'static str, setup: &'static str, argument: &'static str) -> Refused {
    Refused {
        params,
        setup,
        argument,
        head: "",
    }
}

const REFUSED: [Refused; 10] = [
    given("", "a = \"a\"\nb = \"b\"", "max(a, b)"),
    given("", "names = [\"a\"]", "min(names)"),
    given("", "names = [\"a\"]", "names[0]"),
    given("names: list[str]", "", "names[0]"),
    given("", "", "load()[0]"),
    given("", "", "T"),
    Refused {
        params: "names: list[str]",
        setup: "",
        argument: "n",
        head: "for n in names:",
    },
    given("p: P", "", "p.a"),
    given("read s: str", "", "s"),
    given("", "item = C()", "item.name"),
];

/// The program with this line, and where its last line stands.
fn program(refused: &Refused, extra: &str, line: &str) -> String {
    let params = match (refused.params, extra) {
        (params, "") => params.to_owned(),
        ("", extra) => extra.to_owned(),
        (params, extra) => format!("{params}, {extra}"),
    };
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for setup in refused.setup.lines() {
        source.push_str(&format!("    {setup}\n"));
    }
    if refused.head.is_empty() {
        source.push_str(&format!("    {line}\n"));
    } else {
        source.push_str(&format!("    {}\n        {line}\n", refused.head));
    }
    source
}

fn one_error(source: &str) -> Value {
    let (plain, mut values) = report(source, 1);
    assert_eq!(values.len(), 1, "{plain}");
    values.pop().unwrap()
}

fn labels(value: &Value) -> Vec<String> {
    value["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| place["label"].as_str().unwrap().to_owned())
        .collect()
}

/// The call is refused as `y = argument` is, with the same code and words.
fn same_as_assignment(refused: &Refused, extra: &str, call: &str, owned_by_body: bool) {
    let assigned = program(refused, extra, &format!("y = {}", refused.argument));
    let called = program(refused, extra, call);
    let from = one_error(&assigned);
    assert_ne!(from["code"], "M3108", "{from}");
    let to = one_error(&called);
    let context = format!("{to}\nin\n{called}");
    assert_eq!(to["code"], from["code"], "{context}");
    assert_eq!(to["message"], from["message"], "{context}");
    assert_eq!(to["cause"], from["cause"], "{context}");
    let words = |value: &Value| -> Vec<String> {
        help(value)
            .into_iter()
            .map(|line| line.replace("y = ", ""))
            .collect()
    };
    assert_eq!(words(&to), words(&from), "{context}");
    for item in to["help"].as_array().unwrap() {
        assert!(item["edits"].as_array().unwrap().is_empty(), "{context}");
    }
    let at = called.rfind(refused.argument).unwrap();
    assert_eq!(
        span(&to["span"]),
        at..at + refused.argument.len(),
        "{context}"
    );
    let (found, expected) = (labels(&to), labels(&from));
    assert!(found.starts_with(&expected), "{context}");
    if owned_by_body {
        assert_eq!(
            found.last().map(String::as_str),
            Some("takes ownership"),
            "{context}"
        );
    }
}

#[test]
fn a_parameter_with_the_word_refuses_what_an_assignment_refuses() {
    let mut cases = Cases::default();
    for refused in &REFUSED {
        cases.case(refused.argument, || {
            same_as_assignment(refused, "", &format!("eat({})", refused.argument), false);
        });
        cases.case(format!("{} by name", refused.argument), || {
            same_as_assignment(refused, "", &format!("eat(s={})", refused.argument), false);
        });
    }
    cases.finish();
}

#[test]
fn a_parameter_that_its_body_makes_owned_refuses_it_too() {
    let mut cases = Cases::default();
    for refused in &REFUSED {
        cases.case(refused.argument, || {
            same_as_assignment(
                refused,
                "",
                &format!("_ = keep({})", refused.argument),
                true,
            );
        });
    }
    cases.finish();
}

#[test]
fn a_callable_type_refuses_it_too() {
    let mut cases = Cases::default();
    for refused in &REFUSED {
        cases.case(refused.argument, || {
            same_as_assignment(
                refused,
                "h: fn(owned str) -> unit",
                &format!("h({})", refused.argument),
                false,
            );
        });
    }
    cases.finish();
}

#[test]
fn a_field_of_a_record_refuses_it_too() {
    let mut cases = Cases::default();
    for refused in &REFUSED {
        cases.case(refused.argument, || {
            same_as_assignment(refused, "", &format!("_ = R({})", refused.argument), false);
        });
    }
    cases.finish();
}

const READING: &str = "fn f(p: P, read s: str, names: list[str]):
    a = \"a\"
    b = \"b\"
    item = C()
    look(max(a, b))
    look(min(names))
    look(names[0])
    look(load()[0])
    look(T)
    look(p.a)
    look(s)
    look(item.name)
    for n in names:
        look(n)
";

#[test]
fn a_parameter_that_only_reads_accepts_all_of_these() {
    passes(&format!("{DECLARED}{READING}"));
}

/// One M3108 at the «argument», and the program with its edit has no message.
fn edit_is_enough(source: &str) {
    let value = one_error(source);
    assert_eq!(value["code"], "M3108", "{value}\n{source}");
    let edits: Vec<_> = value["help"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|item| item["edits"].as_array().unwrap())
        .collect();
    assert_eq!(edits.len(), 1, "{value}");
    let mut fixed = source.to_owned();
    fixed.insert_str(
        span(&edits[0]["span"]).start,
        edits[0]["text"].as_str().unwrap(),
    );
    report(&fixed, 0);
}

#[test]
fn each_missing_move_has_an_edit_that_is_enough() {
    let mut cases = Cases::default();
    for (setup, call) in [
        ("word = \"a\"", "eat(word)"),
        ("word = \"a\"", "_ = keep(word)"),
        ("word = \"a\"", "_ = R(word)"),
        ("pair = (\"a\", 1)", "eat(pair[0])"),
        ("p = P(\"a\")", "eat(p.a)"),
        ("p = P(\"a\")", "_ = keep(p.a)"),
        ("word = \"a\"\nother = word", "eat(other)"),
        ("word = load()", "eat(word.remove(0))"),
    ] {
        cases.case(call, || {
            let source = format!(
                "{DECLARED}fn f():\n    {}\n    {call}\n",
                setup.replace('\n', "\n    ")
            );
            if call.contains("remove") {
                // What `remove` gives out is a fresh value.
                passes(&source);
            } else {
                edit_is_enough(&source);
            }
        });
    }
    cases.case("an owned parameter", || {
        edit_is_enough(&format!("{DECLARED}fn f(owned s: str):\n    eat(s)\n"));
    });
    cases.finish();
}

#[test]
fn a_captured_value_that_is_handed_over_leaves_the_function_out() {
    let mut cases = Cases::default();
    for call in [
        "eat(a)",
        "eat(move a)",
        "_ = keep(a)",
        "_ = keep(move a)",
        "_ = R(a)",
        "_ = R(move a)",
    ] {
        cases.case(call, || {
            let source =
                format!("{DECLARED}fn f():\n    a = \"a\"\n    g = fn () -> unit:\n        {call}\n    g()\n");
            let (messages, left) = answer(&source);
            assert!(messages.is_empty(), "{messages:?} in\n{source}");
            assert_eq!(left.len(), 1, "{left:?} in\n{source}");
        });
    }
    cases.finish();
}

const NUMBERS: &str = "record V:
    x: int
fn bump(write i: int):
    i += 1
fn move_x(write v: V):
    v.x += 1
";

#[test]
fn a_copied_loop_variable_can_be_given_to_a_write_parameter() {
    let mut cases = Cases::default();
    cases.case("a number", || {
        passes(&format!(
            "{NUMBERS}fn f(xs: list[int]):\n    for x in xs:\n        bump(x)\n        print(x)\n"
        ));
    });
    cases.case("a record of numbers", || {
        passes(&format!(
            "{NUMBERS}fn f(points: list[V]):\n    for p in points:\n        move_x(p)\n        print(p.x)\n"
        ));
    });
    cases.case("a part of the copy stays refused", || {
        let source =
            format!("{NUMBERS}fn f(points: list[V]):\n    for p in points:\n        bump(p.x)\n");
        let value = one_error(&source);
        assert_eq!(value["code"], "M3106", "{value}");
        assert_eq!(
            value["message"], "Cannot change p.x on a copy of a loop element",
            "{value}"
        );
    });
    cases.finish();
}

/// The access of the parameter `x` of `f`.
fn access(source: &str) -> Option<&'static str> {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    let codes: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    assert!(codes.is_empty(), "{codes:?} in\n{source}");
    let at = source.find("fn f(x").unwrap() + "fn f(".len();
    checked.parameter_access(at as u32)
}

#[test]
fn a_take_that_no_path_reaches_does_not_make_a_parameter_owned() {
    let mut cases = Cases::default();
    for body in [
        "    return\n    a = x\n",
        "    panic(\"no\")\n    a = x\n",
        "    return\n    eat(move x)\n",
        "    return\n    drop(x)\n",
        "    return\n    all = [x]\n",
        "    for i in 0 to 2:\n        break\n        a = x\n",
        "    for i in 0 to 2:\n        continue\n        a = x\n",
        "    if c:\n        return\n    else:\n        return\n    a = x\n",
    ] {
        cases.case(body, || {
            let source = format!("{DECLARED}fn f(x: str, c: bool):\n{body}");
            assert_eq!(access(&source), Some("read"), "{source}");
            passes(&format!(
                "{source}fn g():\n    a = \"a\"\n    f(a, True)\n    print(a)\n"
            ));
        });
    }
    cases.case("a take that a path reaches does", || {
        let source = format!("{DECLARED}fn f(x: str, c: bool):\n    if c:\n        a = x\n");
        assert_eq!(access(&source), Some("owned"), "{source}");
    });
    cases.finish();
}
