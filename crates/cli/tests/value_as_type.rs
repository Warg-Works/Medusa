//! M26.13.1: only a type names a type.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, within};
use semantics::{Example, accepts};

/// One M2036 at the «name» with these words, and with a related place at the ‹declaration› or
/// none.
fn not_a_type(cases: &mut Cases, marked: &str, said: &str) {
    cases.case(marked, || {
        let example = Example::new(marked);
        let declared = example.related.first().cloned();
        let plain = marked.replace(['‹', '›'], "");
        let value = within(&plain, &["M2036"]);
        assert_eq!(value["message"], said);
        let related = value["related"].as_array().unwrap();
        match declared {
            Some(declared) => {
                assert_eq!(related.len(), 1, "{value}");
                assert_eq!(related[0]["label"], "Declared here");
                assert_eq!(related[0]["span"], example.span(&declared), "{value}");
            }
            None => assert!(related.is_empty(), "{value}"),
        }
    });
}

/// The ways a name stands in a type: alone and as a part. `@` is the name. What is declared
/// with it is used afterwards, and gets no message.
const TYPES: [&str; 6] = [
    "y: @ = 1\n    k: str = y",
    "y: list[@] = []\n    y.append(1)\n    k: str = y[0]",
    "y: @? = None\n    k: str = y",
    "y: @ | int = 1\n    k: str = y",
    "y: fn(@) -> int = g\n    k: str = y(1)",
    "y: dict[str, @] = {}\n    k: str = y[\"a\"]",
];

const HEAD: &str = "fn g(a: int) -> int = a\n";

/// Each use of the name in a type, in the body of a function after these lines. The first
/// line holds the ‹declaration›.
fn declared_names(
    cases: &mut Cases,
    params: &str,
    lines: &str,
    indent: &str,
    name: &str,
    kind: &str,
) {
    for ty in TYPES {
        let ty = ty
            .replace('@', &format!("«{name}»"))
            .replace("\n    ", &format!("\n{indent}"));
        let source = format!("{HEAD}fn f({params}):\n{lines}{indent}{ty}\n");
        not_a_type(cases, &source, &format!("{name} is a {kind}, not a type"));
    }
}

#[test]
fn a_parameter_or_a_local_is_no_type() {
    let mut cases = Cases::default();
    declared_names(&mut cases, "‹x›: int", "", "    ", "x", "variable");
    declared_names(&mut cases, "", "    ‹x› = 1\n", "    ", "x", "variable");
    declared_names(
        &mut cases,
        "",
        "    ‹x›: int = 1\n",
        "    ",
        "x",
        "variable",
    );
    declared_names(&mut cases, "", "    ‹X› = 1\n", "    ", "X", "constant");
    cases.finish();
}

#[test]
fn a_name_from_a_loop_or_a_pattern_is_no_type() {
    let mut cases = Cases::default();
    declared_names(
        &mut cases,
        "",
        "    for ‹x› in 0 to 3:\n",
        "        ",
        "x",
        "variable",
    );
    declared_names(
        &mut cases,
        "n: int",
        "    match n:\n        case ‹x›:\n",
        "            ",
        "x",
        "variable",
    );
    cases.finish();
}

#[test]
fn a_name_from_a_comprehension_is_no_type() {
    let mut cases = Cases::default();
    for form in [
        "sizeof(«x»)",
        "sizeof(list[«x»])",
        "alignof(«x»)",
        "parse[«x»](\"1\")",
        "bitcast[«x»](1.0)",
    ] {
        let source = format!("fn f(d: list[int]):\n    _ = [{form} for ‹x› in d]\n");
        not_a_type(&mut cases, &source, "x is a variable, not a type");
    }
    cases.finish();
}

#[test]
fn the_other_places_that_hold_a_type() {
    let mut cases = Cases::default();
    for form in [
        "sizeof(«x»)",
        "sizeof(tuple[int, «x»])",
        "alignof(«x»)",
        "parse[«x»](\"1\")",
        "bitcast[«x»](1.0)",
    ] {
        let source = format!("fn f(‹x›: int):\n    _ = {form}\n");
        not_a_type(&mut cases, &source, "x is a variable, not a type");
    }
    cases.finish();
}

#[test]
fn a_function_of_the_prelude_and_a_module_are_no_types() {
    let mut cases = Cases::default();
    for (name, kind) in [
        ("len", "function"),
        ("print", "function"),
        ("checked", "module"),
        ("memory", "module"),
    ] {
        let said = format!("{name} is a {kind}, not a type");
        for source in [
            format!("fn f(x: «{name}»):\n    pass\n"),
            format!("fn f() -> list[«{name}»]:\n    return []\n"),
            format!("fn f():\n    y: list[«{name}»] = []\n"),
            format!("fn f():\n    y: «{name}»? = None\n"),
            format!("fn f():\n    y: «{name}» | int = 1\n"),
            format!("fn f(x: fn(«{name}») -> int):\n    pass\n"),
            format!("fn f(x: dict[str, «{name}»]):\n    pass\n"),
            format!("fn f():\n    _ = sizeof(«{name}»)\n"),
            format!("record R:\n    a: «{name}»\n"),
            format!("alias B = «{name}»\n"),
        ] {
            not_a_type(&mut cases, &source, &said);
        }
    }
    cases.finish();
}

#[test]
fn what_names_a_type_stays() {
    let mut cases = Cases::default();
    for source in [
        "fn f[T](a: T):\n    y: T = a\n    _ = y\n",
        "fn f():\n    x = 1\n    y: int = x\n    _ = y\n",
        "record R:\n    a: int\nfn f(x: R):\n    y: list[R] = [x]\n    _ = y\n",
        "N = 3\nfn f(a: array[int, N]):\n    pass\n",
        "fn f(n: int, t: tensor[f32, (n,)]):\n    pass\n",
        "fn f[T: Numeric](a: T):\n    pass\n",
        "fn f[T: Send](a: T):\n    pass\n",
        "fn f(a: result[int, StatsError]):\n    pass\n",
    ] {
        cases.case(source, || {
            let found = answer(source);
            assert!(
                !found
                    .codes()
                    .iter()
                    .any(|code| matches!(*code, "M2002" | "M2036")),
                "{:?}",
                found.messages
            );
        });
    }
    let hidden = "fn f():\n    y: int = 1\n    int = 2\n    _ = int + y\n";
    cases.case(hidden, || accepts(hidden));
    cases.finish();
}
