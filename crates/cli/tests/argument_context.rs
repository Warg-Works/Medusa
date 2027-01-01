//! The matched parameter passes its type to the literals of an argument.
//! @spec FR-3, FR-4, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{Example, FILE, accepts, observe, rejects, save};
use support::Folder;

const OVER: &str = "200 + 100 exceeds the u8 maximum of 255";

/// One program for each way in which an argument finds its parameter.
fn calls(ty: &str, value: &str) -> Vec<String> {
    let call = |params: &str, args: &str| {
        format!("fn f({params}):\n    pass\nfn main():\n    f({args})\n")
    };
    vec![
        call(&format!("n: {ty}"), value),
        call(&format!("n: {ty}, /"), value),
        call(&format!("a: bool, n: {ty}"), &format!("n={value}, a=True")),
        call(&format!("*, n: {ty}"), &format!("n={value}")),
        call(&format!("a: u8 = 1, n: {ty} = 0"), &format!("n={value}")),
        call(&format!("*values: {ty}"), value),
        call(
            &format!("a: bool, *values: {ty}"),
            &format!("True, 1, {value}"),
        ),
        format!("fn main():\n    f({value})\nfn f(n: {ty}):\n    pass\n"),
        format!("fn run(g: fn({ty}) -> bool) -> bool = g({value})\n"),
        format!("fn f(n: {ty}) -> {ty}:\n    return f({value})\n"),
    ]
}

/// The call is refused once, at a place within the marked argument.
fn only_unmatched(marked: &str) {
    let example = Example::new(marked);
    let folder = Folder::new();
    save(&folder, &example.source);
    let (plain, values) = observe(&folder, &["check", FILE], 1, 0);
    assert_eq!(values[0]["code"], "M2024", "{plain}");
    let start = values[0]["span"]["start"]["offset"].as_u64().unwrap() as usize;
    assert!(example.primary[0].contains(&start), "{plain}");
}

#[test]
fn arithmetic_in_an_argument_is_computed_in_the_type_of_its_parameter() {
    for value in [
        "9223372036854775807 + 1",
        "-(9223372036854775807 + 2)",
        "3037000500 * 3037000500",
    ] {
        for source in calls("i128", value) {
            accepts(&source);
        }
    }
}

#[test]
fn an_argument_reports_the_operation_that_fails_in_its_parameter_type() {
    for source in calls("u8", "200 «+» 100") {
        let error = rejects(&source, "M2012", &[]);
        assert_eq!(error["message"], OVER, "{source}");
    }
}

#[test]
fn the_parameter_type_goes_through_arms_items_and_nested_calls() {
    for source in [
        "fn f(n: u8):\n    pass\nfn g(flag: bool):\n    f(1 if flag else 200 «+» 100)\n",
        "fn f(n: list[u8]):\n    pass\nfn main():\n    f([1, 200 «+» 100])\n",
        "fn g(x: u8) -> u8 = x\nfn f(n: u8):\n    pass\nfn main():\n    f(g(200 «+» 100))\n",
        "fn g(x: u8) -> u64 = 1\nfn f(n: u64):\n    pass\nfn main():\n    f(g(200 «+» 100))\n",
    ] {
        let error = rejects(source, "M2012", &[]);
        assert_eq!(error["message"], OVER, "{source}");
    }
    types(
        "fn f(n: u8, x: f32):\n    pass\nfn main():\n    f(x=«0.5» * «2», n=«1» + «2»)\n",
        &["f32", "f32", "u8", "u8"],
    );
    accepts("fn f(n: u8):\n    pass\nfn main():\n    if False:\n        f(200 + 100)\n");
}

#[test]
fn an_argument_without_a_parameter_gets_no_type_and_one_message() {
    // 300 fits the i64 that a literal has by itself.
    only_unmatched("fn f(n: u8):\n    pass\nfn main():\n    f(1, «200 + 100»)\n");
    rejects(
        "fn f(n: u8):\n    pass\nfn main():\n    f(1, «wrong»=200 + 100)\n",
        "M2024",
        &["wrong"],
    );
    rejects(
        "fn f(n: u8):\n    pass\nfn main():\n    f(‹1›, «n»=200 + 100)\n",
        "M2024",
        &["n"],
    );
}

#[test]
fn a_generic_parameter_supplies_no_type() {
    types(
        "fn f[T](value: T):\n    pass\nfn main():\n    f(«200» + «100»)\n",
        &["i64", "i64"],
    );
    for source in [
        "fn f[T](n: u8, value: T):\n    pass\nfn main():\n    f(200 «+» 100, 200 + 100)\n",
        "fn f[T](value: T, n: u8):\n    pass\nfn main():\n    f(200 + 100, 200 «+» 100)\n",
    ] {
        let error = rejects(source, "M2012", &[]);
        assert_eq!(error["message"], OVER, "{source}");
    }
}
