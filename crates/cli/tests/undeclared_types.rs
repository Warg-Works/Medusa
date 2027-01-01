//! M26.1.2: an undeclared type gets one message, at the annotation, wherever it stands.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, function};
use findings::at;

const FUNCTIONS: &str = "fn g(n: int):\n    pass\n";

/// The uses of a value of a type that is not declared. `@` is the value.
const USES: [&str; 5] = ["z: int = @", "_ = @ + 1", "@ = 3", "g(@)", "_ = @[0]"];

/// Each use of `value` in a function, with one message at the marked annotation.
fn only_the_annotation(cases: &mut Cases, head: &str, params: &str, first: &str, value: &str) {
    for use_of in USES {
        // A write to a constant has a message of its own.
        if use_of == "@ = 3" && value == "N" {
            continue;
        }
        let line = use_of.replace('@', value);
        let lines = if first.is_empty() {
            line
        } else {
            format!("{first}\n{line}")
        };
        let source = format!("{FUNCTIONS}{head}{}", function(params, &lines));
        cases.case(&source, || {
            at(&source, &["M2002"]);
        });
    }
}

#[test]
fn a_field_a_local_and_a_constant() {
    let mut cases = Cases::default();
    only_the_annotation(
        &mut cases,
        "record P:\n    a: «Missing»\n",
        "p: P",
        "",
        "p.a",
    );
    only_the_annotation(&mut cases, "", "", "z2: «Missing» = 1", "z2");
    only_the_annotation(&mut cases, "N: «Missing» = 1\n", "", "", "N");
    cases.finish();
}

#[test]
fn a_list_an_alias_a_distinct_type_and_a_refinement() {
    let mut cases = Cases::default();
    only_the_annotation(
        &mut cases,
        "record P:\n    a: list[«Missing»]\n",
        "p: P",
        "",
        "p.a",
    );
    only_the_annotation(&mut cases, "", "", "xs: list[«Missing»] = []", "xs");
    only_the_annotation(&mut cases, "alias Q = «Missing»\n", "q: Q", "", "q");
    only_the_annotation(&mut cases, "type Q = «Missing»\n", "q: Q", "", "q");
    only_the_annotation(
        &mut cases,
        "type Q: «Missing»:\n    where True\n",
        "q: Q",
        "",
        "q",
    );
    cases.finish();
}

#[test]
fn a_type_deeper_inside_another_one() {
    let mut cases = Cases::default();
    for (ty, value) in [
        ("dict[str, «Missing»]", "x[\"a\"]"),
        ("tuple[int, «Missing»]", "x[1]"),
        ("«Missing»?", "x"),
        ("list[list[«Missing»]]", "x[0][0]"),
    ] {
        only_the_annotation(&mut cases, "", &format!("x: {ty}"), "", value);
    }
    let source = "fn f(x: fn(«Missing») -> int):\n    y: int = x(1)\n";
    cases.case(source, || {
        at(source, &["M2002"]);
    });
    cases.finish();
}

#[test]
fn an_unrelated_error_in_the_same_function_is_still_reported() {
    let mut cases = Cases::default();
    for (head, params, value) in [
        ("record P:\n    a: «Missing»\n", "p: P", "p.a"),
        ("alias Q = «Missing»\n", "q: Q", "q"),
        ("", "x: list[«Missing»]", "x"),
    ] {
        let source = format!(
            "{head}{}",
            function(params, &format!("z: int = {value}\n«s»: str = 1"))
        );
        cases.case(&source, || {
            at(&source, &["M2002", "M2030"]);
        });
    }
    cases.finish();
}
