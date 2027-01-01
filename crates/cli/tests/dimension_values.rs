//! M26.18.3: a calculation in a dimension is a value, and no type is asked of it.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, left_to, within};

const HEAD: &str = "fn n() -> int:\n    return 3\n";

const CALCULATIONS: [&str; 8] = [
    "max(3, 2)",
    "sizeof(int)",
    "len([1])",
    "n()",
    "checked.add(1, 2)",
    "1 + 2",
    "n() * 2",
    "max(n(), len([1, 2]))",
];

/// The places where an annotation can stand, for an array and for a tensor with `@` as
/// one of its dimensions.
const PLACES: [&str; 6] = [
    "fn f(a: @):\n    pass\n",
    "fn f() -> @:\n    return panic(\"a\")\n",
    "fn f(a: @):\n    b: @ = a\n    _ = b\n",
    "alias A = @\n",
    "alias A = @\nfn f(a: A):\n    pass\n",
    "record B:\n    v: @\n",
];

const TYPES: [&str; 4] = [
    "array[int, @]",
    "array[u8, @]",
    "tensor[f32, (@,)]",
    "tensor[f32, (2, @)]",
];

fn programs(dimension: &str) -> Vec<String> {
    TYPES
        .iter()
        .flat_map(|ty| {
            let ty = ty.replace('@', dimension);
            PLACES.map(|place| format!("{HEAD}{}", place.replace('@', &ty)))
        })
        .collect()
}

#[test]
fn a_calculation_has_no_message() {
    let mut cases = Cases::default();
    for calculation in CALCULATIONS {
        for source in programs(calculation) {
            cases.case(&source, || {
                let found = answer(&source);
                assert!(found.messages.is_empty(), "{:?}", found.messages);
                assert!(!found.modules().contains("none"), "{:?}", found.undecided);
            });
        }
    }
    cases.finish();
}

#[test]
fn an_unknown_name_in_a_dimension_is_still_reported() {
    let mut cases = Cases::default();
    for calculation in [
        "missing",
        "missing()",
        "max(missing, 2)",
        "len(missing)",
        "1 + missing",
    ] {
        for source in programs(calculation) {
            cases.case(&source, || {
                let mut codes = answer(&source).codes();
                // An annotation that is written twice says it twice.
                codes.dedup();
                assert_eq!(codes, ["M2002"]);
            });
        }
    }
    cases.finish();
}

#[test]
fn a_function_without_a_call_is_no_dimension() {
    let mut cases = Cases::default();
    for ty in TYPES {
        let ty = ty.replace('@', "«n»");
        for source in [
            format!("{HEAD}fn f(a: {ty}):\n    pass\n"),
            format!("{HEAD}alias A = {ty}\n"),
            format!("{HEAD}record B:\n    v: {ty}\n"),
        ] {
            cases.case(&source, || {
                within(&source, &["M2036"]);
            });
        }
    }
    cases.finish();
}

#[test]
fn a_literal_for_a_calculated_length_waits_for_generics() {
    let mut cases = Cases::default();
    for calculation in CALCULATIONS {
        let ty = format!("array[int, {calculation}]");
        for lines in [
            format!("fn f():\n    x: {ty} = [1, 2]\n"),
            format!("fn f():\n    x: {ty} = [1, 2, 3]\n"),
            format!("fn g(a: {ty}):\n    pass\nfn f():\n    g([1, 2])\n"),
            format!("fn f() -> {ty}:\n    return [1, 2]\n"),
            format!("alias A = {ty}\nfn f():\n    x: A = [1]\n"),
        ] {
            let source = format!("{HEAD}{lines}");
            cases.case(&source, || left_to(&source, "M7"));
        }
    }
    cases.finish();
}

#[test]
fn a_written_length_is_still_compared() {
    let mut cases = Cases::default();
    cases.case("as many as written", || {
        let found = answer("fn f():\n    x: array[int, 3] = [1, 2, 3]\n");
        assert!(found.messages.is_empty(), "{:?}", found.messages);
    });
    cases.case("too few", || {
        within("fn f():\n    x: array[int, 3] = «[1, 2]»\n", &["M2008"]);
    });
    cases.finish();
}
