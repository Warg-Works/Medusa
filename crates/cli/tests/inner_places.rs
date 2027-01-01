//! M26.1.3: a value for an option or a union is judged by what these can hold.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, function, left_to, within};

/// A value in the three places that ask for a type: a local, an argument and a result.
fn places(ty: &str, value: &str) -> [String; 3] {
    let head = "type L: list[int]:\n    where True\n";
    [
        format!("{head}{}", function("", &format!("z: {ty} = {value}"))),
        format!(
            "{head}fn g(a: {ty}):\n    pass\n{}",
            function("", &format!("g({value})"))
        ),
        format!("{head}fn f() -> {ty}:\n    return {value}\n"),
    ]
}

#[test]
fn a_value_that_a_part_can_hold_waits_for_aggregates() {
    let mut cases = Cases::default();
    for (ty, value) in [
        ("list[u8]?", "[1, 2]"),
        ("list[u8]?", "[]"),
        ("tuple[u8, f32]?", "(1, 2)"),
        ("dict[str, u8]?", "{\"a\": 1}"),
        ("L", "[]"),
        ("f32 | str", "1.5"),
        ("u8 | i16", "300"),
        ("char | int", "\"a\""),
        ("list[u8] | str", "[1, 2]"),
    ] {
        for source in places(ty, value) {
            cases.case(&source, || left_to(&source, "M6"));
        }
    }
    cases.finish();
}

#[test]
fn a_literal_that_no_member_can_hold_is_refused_where_it_stands() {
    let mut cases = Cases::default();
    for (ty, value) in [
        ("u8 | i16", "«70000»"),
        ("u8 | i16", "«1.5»"),
        ("list[u8]?", "[«\"a\"»]"),
    ] {
        let source = function("", &format!("z: {ty} = {value}"));
        cases.case(&source, || {
            within(&source, &["M2008", "M2010", "M2030"]);
        });
    }
    cases.finish();
}

#[test]
fn none_beside_a_typed_value_waits_for_aggregates() {
    let mut cases = Cases::default();
    for lines in [
        "y = n if c else None",
        "y = None if c else n",
        "y = match n:\n    case 0 => n\n    case _ => None",
        "y = match n:\n    case 0 => None\n    case _ => n",
        "y = loop:\n    if c:\n        break n\n    break None",
        "y = loop:\n    if c:\n        break None\n    break n",
        "y = [s, None]",
        "y = [None, s]",
    ] {
        let source = function("c: bool, n: int, s: str", lines);
        cases.case(lines, || left_to(&source, "M6"));
    }
    cases.finish();
}
