//! M4.9.2: a function value takes only what its type says (D-52).
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{answer, passes, rejects, report, says, span};
use serde_json::{Value, json};

const DECLARED: &str = "record H:
    run: fn(str) -> str
fn keep(name: str) -> str:
    return name
fn look(name: str) -> str:
    return name.copy()
fn apply(g: fn(str) -> str, x: str) -> str:
    return g(x)
";

fn program(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn the_message_of_a_function_used_as_a_value_is_the_planned_one() {
    let source = "fn keep(name: str) -> str:\n    return name\n\nfn main():\n    stored = keep\n";
    let (plain, values) = report(source, 1);
    assert_eq!(
        plain,
        "error[M3113]: Cannot use keep as a value without owned name\n  --> main.dusa:5:14\n   |\n 5 |     stored = keep\n   |              ^^^^\n  parameter        main.dusa:1:9   fn keep(name: str) -> str:\n  takes ownership  main.dusa:2:12  return name\n  cause: The type fn(str) -> str does not say that keep takes ownership of name.\n  help: Declare the parameter as owned name, so that its type says so.\n"
    );
    let place = |line, column, offset, end_column, end_offset| json!({"file":"main.dusa","start":{"line":line,"column":column,"offset":offset},"end":{"line":line,"column":end_column,"offset":end_offset}});
    assert_eq!(
        values[0],
        json!({"schema":1,"kind":"diagnostic","code":"M3113","severity":"error",
            "message":"Cannot use keep as a value without owned name",
            "cause":"The type fn(str) -> str does not say that keep takes ownership of name.",
            "span":place(5, 14, 68, 18, 72),
            "related":[{"label":"parameter","span":place(1, 9, 8, 13, 12)},
                       {"label":"takes ownership","span":place(2, 12, 38, 16, 42)}],
            "help":[{"message":"Declare the parameter as owned name, so that its type says so.","edits":[]}]})
    );
}

#[test]
fn with_several_such_parameters_the_first_is_named() {
    let value = rejects(
        "fn two(n: int, ‹parameter|x›: str, y: str) -> list[str]:\n    return [‹takes ownership|x›, y]\nfn f():\n    g = «two»\n",
        "M3113",
        &["parameter", "takes ownership"],
    );
    says(
        &value,
        "Cannot use two as a value without owned x",
        "The type fn(i64, str, str) -> list[str] does not say that two takes ownership of x.",
        &["Declare the parameter as owned x, so that its type says so."],
    );
}

/// Each way to use a function as a value, with «keep» at the use.
const USES: [(&str, &str, &str); 13] = [
    ("", "", "g = «keep»\n_ = g(a.copy())"),
    ("", "", "g = look\nif c:\n    g = «keep»\n_ = g(a.copy())"),
    ("", "", "g = «keep» if c else look\n_ = g(a.copy())"),
    ("", "", "g = look if c else «keep»\n_ = g(a.copy())"),
    ("", "", "fs = [«keep»]\n_ = fs[0](a.copy())"),
    ("", "", "fs = [look, «keep»]\n_ = fs[1](a.copy())"),
    ("", "", "t = («keep», 1)\n_ = t[0](a.copy())"),
    ("", "", "d = {\"k\": «keep»}\n_ = d[\"k\"](a.copy())"),
    ("", "", "h = H(«keep»)\n_ = h.run(a.copy())"),
    ("", "", "_ = apply(«keep», a.copy())"),
    ("", "", "_ = apply(g=«keep», x=a.copy())"),
    (
        "fn give() -> fn(str) -> str:\n    return «keep»\n",
        "",
        "g = give()\n_ = g(a.copy())",
    ),
    ("K = «keep»\n", "", "_ = K(a.copy())"),
];

fn used(extra: &str, lines: &str) -> String {
    format!(
        "{extra}{}",
        program("c: bool", &format!("a = \"a\"\n{lines}\nprint(a)"))
    )
}

#[test]
fn each_way_to_use_it_as_a_value_is_refused() {
    let mut cases = Cases::default();
    for (extra, _, lines) in USES {
        let lines = lines.to_owned();
        let name = format!("{extra}{lines}");
        cases.case(name, || {
            // The declarations come first, so that the constant and the function can be found.
            let marked = ownership::marked(&used(extra, &lines));
            let (plain, values) = report(&marked.source, 1);
            assert_eq!(values[0]["code"], "M3113", "{plain}\nin\n{}", marked.source);
            assert_eq!(
                span(&values[0]["span"]),
                marked.primary[0],
                "{plain}\nin\n{}",
                marked.source
            );
        });
    }
    cases.finish();
}

#[test]
fn with_the_word_each_use_passes_and_each_call_needs_move() {
    let mut cases = Cases::default();
    let owned = |source: &str| {
        source
            .replace("fn keep(name: str)", "fn keep(owned name: str)")
            .replace("run: fn(str)", "run: fn(owned str)")
            .replace(
                "g: fn(str) -> str, x: str",
                "g: fn(owned str) -> str, owned x: str",
            )
            .replace("return g(x)", "return g(move x)")
            .replace("-> fn(str) -> str", "-> fn(owned str) -> str")
    };
    for (extra, lines) in [
        ("", "g = keep\n_ = g(a.copy())\nprint(a)"),
        ("", "g = keep\n_ = g(move a)"),
        ("", "g = keep if c else keep\n_ = g(a.copy())\nprint(a)"),
        ("", "fs = [keep]\n_ = fs[0](a.copy())\nprint(a)"),
        ("", "t = (keep, 1)\n_ = t[0](a.copy())"),
        ("", "d = {\"k\": keep}\n_ = d[\"k\"](a.copy())"),
        ("", "h = H(keep)\n_ = h.run(a.copy())"),
        ("", "_ = apply(keep, a.copy())"),
        ("", "_ = apply(keep, move a)"),
        (
            "fn give() -> fn(str) -> str:\n    return keep\n",
            "g = give()\n_ = g(move a)",
        ),
        ("K = keep\n", "_ = K(move a)"),
    ] {
        cases.case(lines, || {
            let source = program("c: bool", &format!("a = \"a\"\n{lines}"));
            passes(&owned(&format!("{extra}{source}")));
        });
    }
    cases.case("a missing move through the value", || {
        for call in ["g(a)", "g((a))"] {
            let source = owned(&program(
                "",
                &format!("a = \"a\"\ng = keep\n_ = {call}\nprint(a.copy())"),
            ));
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3108", "{plain}\nin\n{source}");
        }
    });
    cases.finish();
}

#[test]
fn a_call_by_name_is_no_use_as_a_value() {
    let mut cases = Cases::default();
    for call in [
        "_ = keep(move a)",
        "_ = (keep)(move a)",
        "_ = ((keep))(move a)",
        "_ = keep(a.copy())",
        "_ = apply(look, a)",
    ] {
        cases.case(call, || passes(&program("", &format!("a = \"a\"\n{call}"))));
    }
    cases.finish();
}

#[test]
fn one_message_for_each_use_and_none_about_the_calls() {
    let mut cases = Cases::default();
    cases.case("calls through it", || {
        let source = program(
            "",
            "a = \"a\"\ng = keep\nx = g(a)\ny = g(a)\nprint(a)\nprint(x)\nprint(y)",
        );
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3113", "{plain}\nin\n{source}");
    });
    cases.case("two uses", || {
        let source = program("", "g = keep\nh = keep");
        let (plain, values) = report(&source, 2);
        assert!(
            values.iter().all(|value: &Value| value["code"] == "M3113"),
            "{plain}\nin\n{source}"
        );
        let source = program("", "fs = [keep, keep]");
        let (plain, values) = report(&source, 2);
        assert!(
            values.iter().all(|value: &Value| value["code"] == "M3113"),
            "{plain}\nin\n{source}"
        );
    });
    cases.finish();
}

const CALLED: &str = "fn look_l(xs: list[int]):\n    pass\nfn eat_l(owned xs: list[int]):\n    pass\nfn bump_l(write xs: list[int]):\n    pass\n";

fn called(params: &str, lines: &str) -> String {
    let mut source = format!("{CALLED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn a_call_through_a_value_follows_the_type_alone() {
    let mut cases = Cases::default();
    const GIVEN: &str =
        "g: fn(list[int]) -> unit, h: fn(owned list[int]) -> unit, k: fn(write list[int]) -> unit";
    cases.case("reading", || {
        passes(&called(GIVEN, "a = [1]\ng(a)\ng(a)\nprint(len(a))"));
        passes(&called("xs: list[int], g: fn(list[int]) -> unit", "g(xs)"));
        passes(&called("", "v = look_l\na = [1]\nv(a)\nprint(len(a))"));
    });
    cases.case("taking", || {
        for lines in ["a = [1]\nh(a)", "v = eat_l\na = [1]\nv(a)"] {
            let source = called(GIVEN, lines);
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3108", "{plain}\nin\n{source}");
        }
        passes(&called(GIVEN, "a = [1]\nh(move a)"));
        passes(&called("", "v = eat_l\na = [1]\nv(move a)"));
        passes(&called(GIVEN, "h([1])"));
    });
    cases.case("changing", || {
        passes(&called(GIVEN, "a = [1]\nk(a)\nprint(len(a))"));
        passes(&called("", "v = bump_l\na = [1]\nv(a)\nprint(len(a))"));
        let source = called("xs: list[int], k: fn(write list[int]) -> unit", "k(xs)");
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3106", "{plain}\nin\n{source}");
        assert_eq!(
            values[0]["message"], "Cannot change parameter xs",
            "{plain}"
        );
    });
    cases.finish();
}

/// No message except in `bad`, and the functions are left out at exactly these lines.
fn left_out_at(source: &str, errors: usize, lines: &[usize]) {
    let (messages, mut left) = answer(source);
    assert_eq!(messages.len(), errors, "{messages:?} in\n{source}");
    left.sort_unstable();
    assert_eq!(left, lines, "in\n{source}");
}

const SINK: &str = "fn sink(x: list[int]):\n    defer print(x)\n";
const BAD: &str = "fn bad(x: list[int]):\n    y: str = 1\n";

#[test]
fn a_value_of_a_function_that_is_not_checked_leaves_its_user_out() {
    let mut cases = Cases::default();
    for lines in [
        "fn f():\n    g = sink\n",
        "fn f():\n    g = (sink, 1)\n",
        "fn f():\n    all = [sink]\n",
        "fn f() -> fn(list[int]) -> unit:\n    return sink\n",
        "fn call(g: fn(list[int]) -> unit):\n    pass\nfn f():\n    call(sink)\n",
    ] {
        cases.case(lines, || {
            // The function itself at its `defer`, and the user of its value.
            let use_line = lines
                .lines()
                .position(|line| line.contains("sink"))
                .unwrap()
                + 3;
            left_out_at(&format!("{SINK}{lines}"), 0, &[2, use_line]);
        });
    }
    cases.case("through a constant", || {
        left_out_at(
            &format!("{SINK}K = sink\nfn f():\n    K([1])\n"),
            0,
            &[2, 5],
        );
        left_out_at(
            &format!(
                "{SINK}K = sink\nfn call(g: fn(list[int]) -> unit):\n    pass\nfn f():\n    call(K)\n"
            ),
            0,
            &[2, 7],
        );
    });
    cases.case("an alias of it is not checked either", || {
        left_out_at(
            &format!("{SINK}fn f():\n    h = sink\n    a = [1]\n    h(a)\n    print(len(a))\n"),
            0,
            &[2, 4],
        );
    });
    cases.case("a function with an error", || {
        left_out_at(&format!("{BAD}fn f():\n    g = bad\n"), 1, &[4]);
        left_out_at(&format!("{BAD}K = bad\nfn f():\n    K([1])\n"), 1, &[5]);
    });
    cases.case("parameters that say their access or are copied", || {
        for sink in [
            "fn sink(read x: list[int]):\n    defer print(x)\n",
            "fn sink(write x: list[int]):\n    defer print(x)\n",
            "fn sink(owned x: list[int]):\n    defer print(x)\n",
            "fn sink(x: int):\n    defer print(x)\n",
        ] {
            left_out_at(&format!("{sink}fn f():\n    g = sink\n"), 0, &[2]);
            let argument = if sink.contains("int]") { "[1]" } else { "1" };
            let call = if sink.contains("owned") {
                format!("K({argument})")
            } else if sink.contains("write") {
                format!("a = {argument}\n    K(a)")
            } else {
                format!("K({argument})")
            };
            left_out_at(&format!("{sink}K = sink\nfn f():\n    {call}\n"), 0, &[2]);
        }
    });
    cases.finish();
}

#[test]
fn a_closure_never_owns_by_its_body() {
    let mut cases = Cases::default();
    cases.case("the message", || {
        let value = rejects(
            "fn f():\n    g = fn (‹parameter|x›: str) -> str:\n        return «x»\n",
            "M3107",
            &["parameter"],
        );
        says(
            &value,
            "Cannot move parameter x",
            "A closure must declare that it takes ownership of x.",
            &["Use owned x to take ownership from the caller."],
        );
    });
    for body in [
        "y = «x»\n        print(y)",
        "all = [«x»]\n        print(len(all))",
        "drop(«x»)",
        "y = move «x»\n        print(y)",
    ] {
        cases.case(body, || {
            let source = format!("fn f():\n    g = fn (x: str) -> unit:\n        {body}\n");
            let marked = ownership::marked(&source);
            let (plain, values) = report(&marked.source, 1);
            assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{}", marked.source);
            assert_eq!(span(&values[0]["span"]), marked.primary[0], "{plain}");
        });
    }
    cases.case("a short closure", || {
        let marked = ownership::marked("fn f():\n    g = (x: str) => «x»\n");
        let (plain, values) = report(&marked.source, 1);
        assert_eq!(values[0]["code"], "M3107", "{plain}\nin\n{}", marked.source);
        assert_eq!(span(&values[0]["span"]), marked.primary[0], "{plain}");
    });
    cases.case("with the word", || {
        let closure = "g = fn (owned x: str) -> str:\n    return x";
        passes(&program(
            "",
            &format!("{closure}\na = \"a\"\n_ = g(move a)"),
        ));
        let source = program("", &format!("{closure}\na = \"a\"\n_ = g(a)"));
        let (plain, values) = report(&source, 1);
        assert_eq!(values[0]["code"], "M3108", "{plain}\nin\n{source}");
    });
    cases.case("reading needs no word", || {
        passes(&program(
            "",
            "g = fn (x: str) -> int:\n    return len(x)\na = \"a\"\n_ = g(a)\nprint(a)",
        ));
        passes(&program(
            "",
            "g = fn (x: str) -> str:\n    return x.copy()\na = \"a\"\n_ = g(a)\nprint(a)",
        ));
        passes(&program(
            "",
            "g = fn (x: int) -> int:\n    return x\nn = 1\n_ = g(n)\nprint(n)",
        ));
    });
    cases.finish();
}

#[test]
fn a_declared_name_is_not_used_up_and_a_variable_moves() {
    let mut cases = Cases::default();
    const ADD: &str = "fn add(x: int) -> int:\n    return x + 1\n";
    for lines in [
        "a = add\nb = add\n_ = a(1)\n_ = b(2)",
        "fs = [add, add]\n_ = fs[0](1)",
        "t = (add, add)\n_ = t[1](1)",
        "a = add\n_ = add(1)\nb = add\n_ = a(b(1))",
        "for i in 0 to 2:\n    g = add\n    _ = g(i)",
    ] {
        cases.case(lines, || {
            let mut source = format!("{ADD}fn f():\n");
            for line in lines.lines() {
                source.push_str(&format!("    {line}\n"));
            }
            passes(&source);
        });
    }
    cases.case("a variable moves", || {
        for lines in [
            "g = add\nh = g\n_ = g(1)",
            "g = fn (x: int) -> int:\n    return x\nh = g\n_ = g(1)",
        ] {
            let mut source = format!("{ADD}fn f():\n");
            for line in lines.lines() {
                source.push_str(&format!("    {line}\n"));
            }
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3101", "{plain}\nin\n{source}");
        }
    });
    cases.finish();
}
