//! M4.10.3: each help can be followed. Each program is corrected as its help says and
//! checked again.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{help, passes, report};
use serde_json::Value;

fn one(source: &str, code: &str) -> Value {
    let (plain, mut values) = report(source, 1);
    let value = values.pop().unwrap();
    assert_eq!(value["code"], code, "{plain}\nin\n{source}");
    value
}

const V: &str = "record V:\n    x: float\n";

/// A help that asks for a loop over the indices of `name`.
fn names_an_index(line: &str, name: &str) -> bool {
    line.contains(&format!("{name}["))
}

#[test]
fn a_copied_element_of_a_list_that_can_be_changed_is_written_by_index() {
    let mut cases = Cases::default();
    for params in ["write points: list[V]", "owned points: list[V]"] {
        cases.case(params, || {
            let source = format!("{V}fn f({params}):\n    for p in points:\n        p.x = 0.0\n");
            let value = one(&source, "M3106");
            assert!(
                help(&value)
                    .iter()
                    .any(|line| line.contains("points[i].x = 0.0")),
                "{value}"
            );
            passes(&format!(
                "{V}fn f({params}):\n    for i in 0 to len(points):\n        points[i].x = 0.0\n"
            ));
        });
    }
    cases.case("a local", || {
        let source = format!(
            "{V}fn f():\n    points = [V(1.0)]\n    for p in points:\n        p.x = 0.0\n"
        );
        let value = one(&source, "M3106");
        assert!(
            help(&value)
                .iter()
                .any(|line| line.contains("points[i].x = 0.0")),
            "{value}"
        );
        passes(&format!(
            "{V}fn f():\n    points = [V(1.0)]\n    for i in 0 to len(points):\n        points[i].x = 0.0\n"
        ));
    });
    cases.finish();
}

#[test]
fn a_list_that_only_reads_gets_the_help_of_its_parameter_first() {
    let mut cases = Cases::default();
    for params in ["points: list[V]", "read points: list[V]"] {
        cases.case(params, || {
            let lines = "    for p in points:\n        p.x = 0.0\n";
            let value = one(&format!("{V}fn f({params}):\n{lines}"), "M3106");
            let helps = help(&value);
            let word = if params.starts_with("read") {
                "Replace read points with write points"
            } else {
                "Use write points"
            };
            assert!(helps[0].starts_with(word), "{helps:?}");
            // Followed: the list can be changed now, and the next help is the index.
            let value = one(&format!("{V}fn f(write points: list[V]):\n{lines}"), "M3106");
            assert!(
                help(&value)
                    .iter()
                    .any(|line| line.contains("points[i].x = 0.0")),
                "{value}"
            );
            passes(&format!(
                "{V}fn f(write points: list[V]):\n    for i in 0 to len(points):\n        points[i].x = 0.0\n"
            ));
        });
    }
    cases.finish();
}

#[test]
fn an_element_that_no_index_can_write_is_not_offered_by_index() {
    let mut cases = Cases::default();
    for (what, params, head, change, fixed) in [
        (
            "a view that only reads",
            "points: slice[V]",
            "for p in points:",
            "p.x = 0.0",
            "q = V(p.x)\n        q.x = 0.0",
        ),
        (
            "a set",
            "points: set[tuple[int, int]]",
            "for p in points:",
            "p[0] = 1",
            "q = (p[0], p[1])\n        q[0] = 1",
        ),
        (
            "the keys of a dictionary",
            "points: dict[tuple[int, int], int]",
            "for p in points:",
            "p[0] = 1",
            "q = (p[0], p[1])\n        q[0] = 1",
        ),
        (
            "a variadic parameter",
            "*points: V",
            "for p in points:",
            "p.x = 0.0",
            "q = V(p.x)\n        q.x = 0.0",
        ),
    ] {
        cases.case(what, || {
            let program = |body: &str| format!("{V}fn f({params}):\n    {head}\n        {body}\n");
            let (plain, values) = report(&program(change), 1);
            let code = values[0]["code"].as_str().unwrap();
            assert!(["M3106", "M3107"].contains(&code), "{plain}");
            let helps = help(&values[0]);
            assert!(
                helps.iter().all(|line| !names_an_index(line, "points")),
                "{plain}"
            );
            // Nothing makes a variadic parameter one that can be changed.
            assert!(
                what != "a variadic parameter"
                    || helps.iter().all(
                        |line| !line.contains("write points") && !line.contains("owned points")
                    ),
                "{plain}"
            );
            passes(&program(fixed));
        });
    }
    cases.finish();
}

#[test]
fn a_change_through_a_variadic_parameter_offers_a_new_local_variable() {
    let mut cases = Cases::default();
    for (head, change, fixed) in [
        (
            "for x in xs:",
            "x.append(1)",
            "y = x.copy()\n        y.append(1)",
        ),
        ("for x in xs:", "x[0] = 1", "y = x.copy()\n        y[0] = 1"),
        ("for x in xs:", "bump(x)", "y = x.copy()\n        bump(y)"),
    ] {
        cases.case(change, || {
            let program = |body: &str| {
                format!(
                    "fn bump(write x: list[int]):\n    x.append(1)\nfn f(*xs: list[int]):\n    {head}\n        {body}\n"
                )
            };
            let value = one(&program(change), "M3106");
            let helps = help(&value);
            assert!(
                helps.iter().any(|line| line.contains("new local variable")),
                "{value}"
            );
            assert!(
                helps
                    .iter()
                    .all(|line| !line.contains("write xs") && !line.contains("owned xs")),
                "{value}"
            );
            passes(&program(fixed));
        });
    }
    cases.finish();
}

const T: &str = "T = \"x\"\n";

#[test]
fn a_constant_as_a_default_is_built_anew_and_is_no_take() {
    let mut cases = Cases::default();
    for (what, declared) in [
        ("read", "fn g(read a: str = T):\n    print(a)\n"),
        ("no word", "fn g(a: str = T):\n    print(a)\n"),
        ("owned", "fn g(owned a: str = T):\n    print(a)\n"),
        (
            "owned by its body",
            "fn g(a: str = T) -> str:\n    return a\n",
        ),
        ("public", "public fn g(a: str = T):\n    print(a)\n"),
    ] {
        cases.case(what, || {
            passes(&format!("{T}{declared}fn f():\n    g()\n    g()\n"));
        });
    }
    cases.case("a field", || {
        passes(&format!(
            "{T}record R:\n    a: str = T\nfn f():\n    r = R()\n    s = R()\n    print(r.a)\n    print(s.a)\n"
        ));
    });
    cases.finish();
}

#[test]
fn unpacking_a_write_tuple_is_one_message_for_the_whole() {
    let mut cases = Cases::default();
    let head = "fn f(write t: tuple[str, str]):\n";
    cases.case("the whole", || {
        let source = format!("{head}    (x, y) = t\n");
        let value = one(&source, "M3110");
        assert_eq!(
            value["message"], "Cannot leave write parameter t without a value",
            "{value}"
        );
        assert_eq!(
            help(&value),
            ["Give t a new value before the function ends."],
            "{value}"
        );
        passes(&format!("{head}    (x, y) = t\n    t = (x, y)\n"));
    });
    cases.case("three parts", || {
        let value = one(
            "fn f(write t: tuple[str, str, str]):\n    (x, y, z) = t\n",
            "M3110",
        );
        assert_eq!(
            value["message"], "Cannot leave write parameter t without a value",
            "{value}"
        );
    });
    cases.finish();
}

#[test]
fn the_help_for_a_tuple_says_tuple() {
    let source = "fn f(t: tuple[str, str]):\n    (x, y) = t\n";
    let (plain, values) = report(source, 1);
    let helps: Vec<String> = help(&values[0]);
    assert!(
        helps.iter().all(|line| !line.contains("record"))
            && helps.iter().any(|line| line.contains("tuple")),
        "{plain}"
    );
    assert!(helps.iter().any(|line| line.contains("owned t")), "{plain}");
    passes("fn f(owned t: tuple[str, str]):\n    (x, y) = t\n    print(x)\n    print(y)\n");
}
