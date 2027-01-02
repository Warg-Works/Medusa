//! M4.12.3: a type that a later module decides is not called moved. An enum waits for M6 and a
//! record with type parameters for M7, and so does what holds one, unless another part moves
//! for certain.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{passes, report, span};
use report::Source;

const DECLARED: &str = "enum Color:
    Red
    Green
record Box[T]:
    v: T
record H:
    c: Color
record HB:
    b: Box[int]
    n: int
record HH:
    h: H
record HS:
    c: Color
    s: str
component K:
    n: int = 1
";

/// The types that are not decided yet, with the module that decides.
const WAITING: [(&str, &str); 11] = [
    ("Color", "M6"),
    ("Box[int]", "M7"),
    ("Box[str]", "M7"),
    ("H", "M6"),
    ("HH", "M6"),
    ("HB", "M7"),
    ("tuple[Color, int]", "M6"),
    ("tuple[Box[int], int]", "M7"),
    ("Color?", "M6"),
    ("Box[int]?", "M7"),
    ("tuple[int, H]", "M6"),
];

/// Types that hold a part that moves for certain.
const MOVING: [&str; 4] = [
    "HS",
    "tuple[Color, str]",
    "tuple[Box[int], list[int]]",
    "tuple[H, str]",
];

fn program(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn see(x: int):\n    pass\nfn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The codes of the messages and the module of each function that is left out.
fn said(source: &str) -> (Vec<&'static str>, Vec<&'static str>) {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    (
        checked.diagnostics.iter().map(|d| d.code).collect(),
        checked.left_out().iter().map(|p| p.module).collect(),
    )
}

#[test]
fn copy_is_not_refused_for_a_type_that_is_not_decided() {
    let mut cases = Cases::default();
    for (ty, _) in WAITING {
        cases.case(ty, || passes(&program(&format!("copy v: {ty}"), "pass")));
        cases.case(format!("in a callable type: {ty}"), || {
            passes(&program(&format!("g: fn(copy {ty}) -> unit"), "pass"));
        });
        cases.case(format!("of a closure: {ty}"), || {
            passes(&program(
                "",
                &format!("g = fn (copy v: {ty}) -> unit:\n    pass"),
            ));
        });
    }
    cases.finish();
}

#[test]
fn copy_is_refused_when_another_part_moves_for_certain() {
    let mut cases = Cases::default();
    for ty in MOVING {
        cases.case(ty, || {
            let source = program(&format!("copy v: {ty}"), "pass");
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3112", "{plain}\nin\n{source}");
            assert_eq!(
                values[0]["message"],
                format!("Cannot copy parameter v of type {ty}"),
                "{plain}"
            );
            let at = source.find("copy v").unwrap() + "copy ".len();
            assert_eq!(span(&values[0]["span"]), at..at + 1, "{plain}");
        });
    }
    cases.finish();
}

/// No message, and the function is left out for the module that decides the type.
fn waits(params: &str, lines: &str, module: &str) {
    let source = program(params, lines);
    let (codes, left) = said(&source);
    assert!(codes.is_empty(), "{codes:?} in\n{source}");
    assert_eq!(left, [module], "in\n{source}");
}

#[test]
fn taking_such_a_value_leaves_the_function_out() {
    let mut cases = Cases::default();
    for (ty, module) in WAITING {
        for (params, lines) in [
            (format!("v: {ty}"), "x = v\ny = v"),
            (format!("v: {ty}"), "x = v"),
            (format!("v: {ty}"), "x = (v, 1)"),
            (format!("v: {ty}"), "x = [v]"),
            (format!("read v: {ty}"), "x = v"),
            (format!("owned v: {ty}"), "x = v\ny = v"),
            (format!("copy v: {ty}"), "x = v\ny = v"),
        ] {
            cases.case(format!("{params}: {lines}"), || {
                waits(&params, lines, module);
            });
        }
    }
    for (ty, module) in [("Color", "M6"), ("Box[int]", "M7")] {
        cases.case(format!("{ty}: a list element and an argument"), || {
            waits(&format!("vs: list[{ty}]"), "x = vs[0]", module);
            let source = format!(
                "{DECLARED}fn eat(owned x: {ty}):\n    pass\nfn f(v: {ty}):\n    eat(v)\n    eat(v)\n"
            );
            assert_eq!(said(&source), (Vec::new(), vec![module]), "{source}");
        });
        cases.case(format!("{ty}: return"), || {
            let source = format!("{DECLARED}fn f(v: {ty}) -> {ty}:\n    return v\n");
            assert_eq!(said(&source), (Vec::new(), vec![module]), "{source}");
        });
    }
    cases.finish();
}

#[test]
fn reading_such_a_value_leaves_nothing_out() {
    let mut cases = Cases::default();
    for (ty, _) in WAITING {
        cases.case(ty, || {
            let source = format!(
                "{DECLARED}fn look(v: {ty}):\n    pass\nfn f(v: {ty}, read w: {ty}):\n    look(v)\n    look(v)\n    look(w)\n"
            );
            passes(&source);
        });
    }
    cases.case("what is decided stays as it was", || {
        // A component moves until M6 says otherwise, and so does what holds a text.
        for ty in ["K", "HS", "tuple[Color, str]"] {
            let source = program(&format!("owned v: {ty}"), "x = v\ny = v");
            let (codes, left) = said(&source);
            assert_eq!((codes, left), (vec!["M3101"], Vec::new()), "{source}");
        }
    });
    cases.finish();
}
