//! M26.14.3: a literal for a union waits until its items have types.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, left_to, within};

const HEAD: &str = "fn g(a: int) -> int = a\n";
const PARAMS: &str = "x: list[int], s: str";

/// Two members of a union, and an item of the literal. The second member is the one that fits
/// the `int` inside the item.
const FORMS: [(&str, &str, &str); 7] = [
    ("list[str]", "list[int]", "[x[0]]"),
    ("list[str]", "list[int]", "[g(1)]"),
    ("list[str]", "list[int]", "[x[0] + 1]"),
    ("dict[str, str]", "dict[str, int]", "{s: x[0]}"),
    ("set[str]", "set[int]", "{x[0]}"),
    ("tuple[str, int]", "tuple[int, int]", "(x[0], 1)"),
    ("list[str]", "list[int]", "[x[0], 1]"),
];

/// Where the literal meets the union `{U}`.
const PLACES: [&str; 4] = [
    "fn f({P}):\n    z: {U} = {E}\n",
    "fn take(a: {U}):\n    pass\nfn f({P}):\n    take({E})\n",
    "fn f({P}) -> {U} = {E}\n",
    "fn f({P}):\n    z: ({U})? = {E}\n",
];

#[test]
fn a_fitting_literal_is_left_to_its_module_in_both_orders() {
    let mut cases = Cases::default();
    for (first, second, item) in FORMS {
        for place in PLACES {
            for union in [format!("{first} | {second}"), format!("{second} | {first}")] {
                let source = format!(
                    "{HEAD}{}",
                    place
                        .replace("{P}", PARAMS)
                        .replace("{U}", &union)
                        .replace("{E}", item)
                );
                cases.case(&source, || left_to(&source, "M6"));
            }
        }
    }
    cases.finish();
}

#[test]
fn an_open_item_waits_for_its_evidence() {
    let mut cases = Cases::default();
    for union in ["list[str] | list[int]", "list[int] | list[str]"] {
        let source = function("", &format!("y = []\nz: {union} = [y[0]]\ny.append(1)"));
        cases.case(union, || left_to(&source, "M6"));
        let source = function("", &format!("y = []\ny.append(1)\nz: {union} = [y[0]]"));
        cases.case(format!("evidence before: {union}"), || {
            left_to(&source, "M6")
        });
    }
    cases.finish();
}

#[test]
fn when_no_member_fits_the_item_is_named() {
    let mut cases = Cases::default();
    for (first, second, marked) in [
        ("list[str]", "list[f64]", "[«x[0]»]"),
        ("list[str]", "list[int]", "[s, «x[0]»]"),
    ] {
        for union in [format!("{first} | {second}"), format!("{second} | {first}")] {
            let source = function(PARAMS, &format!("z: {union} = {marked}"));
            cases.case(&source, || {
                within(&source, &["M2008"]);
            });
        }
    }
    // One message for each wrong literal, not one for each member.
    let source = function(PARAMS, "z: list[str] | list[f64] = [x[0], x[1]]");
    cases.case("two wrong items", || {
        assert_eq!(answer(&source).codes(), ["M2008"], "{source}");
    });
    cases.finish();
}
