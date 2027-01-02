//! M4.9.4: `copy` asks for a type that can be copied.
//! @spec FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{marked, passes, report, says, span};
use serde_json::{Value, json};

const DECLARED: &str = "record N:
    i: int
    b: bool
record W:
    s: str
record V:
    w: W
record L:
    xs: list[int]
record S:
    view: slice[int]
";

#[test]
fn the_message_of_a_text_is_the_planned_one() {
    let source = "fn keep(copy name: str) -> str:\n    return name\n";
    let (plain, values) = report(source, 1);
    assert_eq!(
        plain,
        "error[M3112]: Cannot copy parameter name of type str\n  --> main.dusa:1:14\n   |\n 1 | fn keep(copy name: str) -> str:\n   |              ^^^^\n  cause: Values of type str move, so a call cannot make a copy of one.\n  help: Use read name to only read the caller's value.\n  help: Use owned name to take the value over.\n"
    );
    let place = |line, column, offset, end_column, end_offset| json!({"file":"main.dusa","start":{"line":line,"column":column,"offset":offset},"end":{"line":line,"column":end_column,"offset":end_offset}});
    assert_eq!(
        values[0],
        json!({"schema":1,"kind":"diagnostic","code":"M3112","severity":"error",
            "message":"Cannot copy parameter name of type str",
            "cause":"Values of type str move, so a call cannot make a copy of one.",
            "span":place(1, 14, 13, 18, 17),
            "related":[],
            "help":[{"message":"Use read name to only read the caller's value.","edits":[]},
                    {"message":"Use owned name to take the value over.","edits":[]}]})
    );
}

#[test]
fn the_message_of_a_callable_type_names_no_parameter() {
    let program = marked("fn f(g: fn(copy «str») -> str):\n    pass\n");
    let (plain, values) = report(&program.source, 1);
    let value = &values[0];
    assert_eq!(value["code"], "M3112", "{plain}");
    assert_eq!(span(&value["span"]), program.primary[0], "{plain}");
    assert_eq!(value["related"], json!([]), "{plain}");
    says(
        value,
        "Cannot copy an argument of type str",
        "Values of type str move, so a call cannot make a copy of one.",
        &[
            "Use read to only read the caller's value.",
            "Use owned to take the value over.",
        ],
    );
}

/// One M3112 at the «name» of the parameter, with the helps for it.
fn refused(input: &str) -> Value {
    let program = marked(input);
    let (plain, values) = report(&program.source, 1);
    let value = values[0].clone();
    assert_eq!(value["code"], "M3112", "{plain}\nin\n{}", program.source);
    let name = &program.source[program.primary[0].clone()];
    assert_eq!(span(&value["span"]), program.primary[0], "{plain}");
    let message = value["message"].as_str().unwrap();
    assert!(
        message.starts_with(&format!("Cannot copy parameter {name} of type ")),
        "{plain}"
    );
    let ty = message.rsplit(" of type ").next().unwrap();
    assert_eq!(
        value["cause"],
        format!("Values of type {ty} move, so a call cannot make a copy of one."),
        "{plain}"
    );
    let helps: Vec<_> = value["help"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["message"].as_str().unwrap())
        .collect();
    assert_eq!(
        helps,
        [
            format!("Use read {name} to only read the caller's value."),
            format!("Use owned {name} to take the value over."),
        ],
        "{plain}"
    );
    value
}

/// Each type that moves, as a parameter is written and as a message may name it.
const MOVING: [&str; 13] = [
    "str",
    "list[int]",
    "dict[str, int]",
    "set[int]",
    "slice[write int]",
    "fn() -> int",
    "owned fn(int) -> int",
    "W",
    "V",
    "L",
    "tuple[int, str]",
    "str?",
    "tuple[int, list[int]]?",
];

#[test]
fn each_type_that_moves_is_refused() {
    let mut cases = Cases::default();
    for ty in MOVING {
        cases.case(ty, || {
            refused(&format!("{DECLARED}fn f(copy «x»: {ty}):\n    pass\n"));
        });
    }
    cases.finish();
}

#[test]
fn a_function_of_each_kind_is_refused() {
    let mut cases = Cases::default();
    cases.case("public", || {
        refused("public fn f(copy «x»: str):\n    pass\n");
    });
    cases.case("private with a body that reads", || {
        refused("fn f(copy «x»: str) -> int:\n    return len(x)\n");
    });
    cases.case("a method of a component", || {
        refused(
            "component C:\n    v: int = 0\n    fn get(copy «x»: str) -> int:\n        return 1\n",
        );
    });
    cases.case("a closure", || {
        refused("fn f():\n    g = fn (copy «x»: str) -> unit:\n        pass\n");
    });
    cases.case("a function that is left out for its body", || {
        refused("fn f(copy «x»: list[int]):\n    defer print(x)\n");
    });
    cases.case("a function that takes the value", || {
        refused("fn f(copy «x»: str) -> str:\n    return x\n");
    });
    cases.case("a function that changes it", || {
        refused("fn f(copy «x»: list[int]):\n    x.append(1)\n");
    });
    cases.finish();
}

#[test]
fn one_message_whatever_the_callers_do() {
    let mut cases = Cases::default();
    for call in [
        "a = \"A\"\n    b = f(a)\n    print(a)\n    print(b)",
        "a = \"A\"\n    b = f(a)\n    c = f(a)\n    print(a)",
        "b = f(\"z\")",
        "a = \"A\"\n    b = f(move a)",
    ] {
        cases.case(call, || {
            refused(&format!(
                "fn f(copy «x»: str) -> str:\n    return x\nfn g():\n    {call}\n"
            ));
        });
    }
    cases.case("two parameters are two messages", || {
        let source = "fn f(copy x: str, copy y: list[int]):\n    pass\n";
        let (plain, values) = report(source, 2);
        assert!(
            values.iter().all(|value| value["code"] == "M3112"),
            "{plain}"
        );
    });
    cases.finish();
}

#[test]
fn a_callable_type_in_any_place_is_refused_at_the_type() {
    let mut cases = Cases::default();
    for source in [
        "fn f(g: fn(int, copy «list[int]») -> unit):\n    pass\n",
        "fn f() -> fn(copy «str») -> unit:\n    panic(\"no\")\n",
        "record R:\n    g: fn(copy «str») -> unit\n",
        "fn f(gs: list[fn(copy «str») -> unit]):\n    pass\n",
        "fn f(g: fn(fn(copy «str») -> unit) -> unit):\n    pass\n",
    ] {
        cases.case(source, || {
            let program = marked(source);
            let (plain, values) = report(&program.source, 1);
            assert_eq!(
                values[0]["code"], "M3112",
                "{plain}\nin\n{}",
                program.source
            );
            assert_eq!(span(&values[0]["span"]), program.primary[0], "{plain}");
        });
    }
    cases.finish();
}

#[test]
fn a_type_that_can_be_copied_passes() {
    let mut cases = Cases::default();
    for ty in [
        "int",
        "i32",
        "u8",
        "f32",
        "float",
        "bool",
        "slice[int]",
        "slice[str]",
        "slice[list[int]]",
        "N",
        "S",
        "tuple[int, bool]",
        "tuple[N, slice[int]]",
        "int?",
        "N?",
    ] {
        cases.case(ty, || {
            passes(&format!("{DECLARED}fn f(copy x: {ty}):\n    pass\n"));
        });
    }
    cases.case("a callable type", || {
        passes("fn f(g: fn(copy int, copy slice[int]) -> unit):\n    pass\n");
    });
    cases.finish();
}

#[test]
fn a_type_parameter_waits() {
    let source = "fn f[T](copy x: T):\n    pass\n";
    let (messages, _) = ownership::answer(source);
    assert!(messages.is_empty(), "{messages:?}");
}
