//! Every link of a chain of calls and indices is checked like the first one.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::{Told, at, report};
use semantics::accepts;

const HELPERS: &str = "fn identity(n: int) -> int = n\nfn make() -> fn(int) -> int = identity\nfn bytes() -> list[u8] = [1]\nfn byte(n: u8) -> u8 = n\nfn maker() -> fn(u8) -> u8 = byte\nfn lists(n: int) -> list[int] = [n]\nfn lister() -> fn(int) -> list[int] = lists\nfn deep() -> fn(int) -> fn(u8) -> u8:\n    return picker\nfn picker(n: int) -> fn(u8) -> u8 = byte\n";

fn program(body: &str) -> String {
    format!("{HELPERS}fn run(xs: list[list[int]]):\n    {body}\n")
}

#[test]
fn each_link_has_the_type_of_the_one_before_it() {
    accepts(&program(
        "x: int = lister()(1).copy()[0]\n    y: u8 = deep()(1)(200)\n    z: int = (make())(1)",
    ));
    at(&program("«x»: str = lister()(1).copy()[0]"), &["M2030"]);
}

/// The one error lies at the call whose parenthesis is the last one of `callee`.
fn not_callable(body: &str, callee: &str) -> Told {
    let source = program(body);
    let mut found = report(&source, 1);
    let found = found.pop().unwrap();
    assert_eq!(found.code(), "M2021", "{}", found.words());
    let first = source.find(callee).unwrap();
    let parenthesis = first + callee.len();
    let place = &found.value["span"];
    let offset = |end: &str| place[end]["offset"].as_u64().unwrap() as usize;
    assert!(
        offset("start") >= first && offset("start") <= parenthesis && offset("end") >= parenthesis,
        "{}",
        found.at
    );
    found
}

#[test]
fn a_result_that_is_not_callable_is_reported_at_the_second_call() {
    let source = "fn four() -> int = 4\nfn g():\n    _ = four()()\n";
    let found = report(source, 1);
    assert_eq!(found[0].code(), "M2021");
    assert!(found[0].related.iter().any(|place| place == "four"));
    let words = found[0].words();
    assert!(words.contains("int") || words.contains("i64"), "{words}");
    not_callable("_ = (make()(1))()", "(make()(1))");
    not_callable("_ = maker()(1)()", "maker()(1)");
}

#[test]
fn arguments_of_every_link_are_bound_and_take_their_types() {
    accepts(&program("a = maker()(200)\n    b = deep()(1)(255)"));
    at(&program("_ = make()(«False»)"), &["M2025"]);
    at(&program("_ = (make())(«False»)"), &["M2025"]);
    at(&program("_ = maker()(«300»)"), &["M2010"]);
    at(&program("_ = deep()(1)(«300»)"), &["M2010"]);
    at(&program("_ = make()(1, «2»)"), &["M2024"]);
    let found = report(&program("_ = make()()"), 1);
    assert_eq!(found[0].code(), "M2024");
}

#[test]
fn a_method_after_a_call_or_an_index_is_checked() {
    accepts(&program("bytes().append(200)\n    xs[0].append(1)"));
    at(&program("bytes().append(200 «+» 100)"), &["M2012"]);
    at(&program("xs[0].append(«True»)"), &["M2008"]);
    at(&program("(xs[0]).append(«True»)"), &["M2008"]);
    at(&program("(bytes()).append(«300»)"), &["M2008"]);
}

#[test]
fn a_suffix_does_not_hide_a_failed_conversion() {
    at(&program("_ = «i8»(128)()"), &["M2013"]);
    let found = report("fn f(x: int):\n    _ = f32(x)()\n", 1);
    assert_eq!(found[0].code(), "M2021");
}
