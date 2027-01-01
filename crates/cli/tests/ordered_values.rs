//! M26.2.5: the minimum and the maximum take exactly the types that `<` takes.
//! @spec FR-3, FR-4, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, within};
use semantics::accepts;

const HEAD: &str = "record R:\n    x: int\nenum E:\n    A\ntype D = int\ntype P: int:\n    where value > 0\ncomponent C:\n    n: int\nrecord O:\n    x: int\n@operator(\"<\")\nfn less(a: O, b: O) -> bool = True\n";

const TYPES: [&str; 16] = [
    "int",
    "u8",
    "f32",
    "str",
    "char",
    "bool",
    "unit",
    "tuple[int, str]",
    "list[int]",
    "int?",
    "R",
    "E",
    "D",
    "C",
    "P",
    "O",
];

fn program(ty: &str, lines: &str) -> String {
    let params = format!("a: {ty}, b: {ty}, xs: list[{ty}]");
    format!("{HEAD}{}", function(&params, lines))
}

/// A way to ask for a minimum or a maximum, and whether it takes one collection.
const FORMS: [(&str, bool); 6] = [
    ("min(a, b)", false),
    ("max(a, b)", false),
    ("min(xs)", true),
    ("max(xs)", true),
    ("min(q for q in xs)", true),
    ("max(q for q in xs)", true),
];

#[test]
fn each_type_is_ordered_for_both_or_for_none() {
    let mut cases = Cases::default();
    for ty in TYPES {
        let less = answer(&program(ty, "_ = a < b"));
        let refused = !less.messages.is_empty();
        let later = less.modules();
        for (form, _) in FORMS {
            let source = program(ty, &format!("_ = {form}"));
            cases.case(format!("{ty}: {form}"), || {
                let found = answer(&source);
                if refused {
                    assert_eq!(found.codes(), ["M2025"], "{source}");
                } else {
                    assert_eq!(found.codes(), [""; 0], "{source}");
                    if !later.is_empty() {
                        assert!(
                            !found.undecided.is_empty(),
                            "`<` is listed and {form} is not"
                        );
                    }
                }
                assert!(!found.modules().contains("none"), "{source}");
            });
        }
    }
    cases.finish();
}

#[test]
fn records_and_bools_are_refused_at_the_argument() {
    let mut cases = Cases::default();
    for ty in ["R", "bool"] {
        for marked in [
            "_ = min(«a», «b»)",
            "_ = max(«a», «b»)",
            "_ = min(«xs»)",
            "_ = max(«xs»)",
        ] {
            let source = program(ty, marked);
            cases.case(format!("{ty}: {marked}"), || {
                within(&source, &["M2025"]);
            });
        }
    }
    for literal in [
        "min(R(1), R(2))",
        "max([R(1)])",
        "min(True, False)",
        "max([True, False])",
    ] {
        let source = program("int", &format!("_ = {literal}"));
        cases.case(literal, || assert_eq!(answer(&source).codes(), ["M2025"]));
    }
    cases.finish();
}

#[test]
fn a_type_with_its_own_less_than_waits_for_overloads() {
    let mut cases = Cases::default();
    for (form, _) in FORMS {
        let source = program("O", &format!("_ = {form}"));
        cases.case(form, || {
            let found = answer(&source);
            assert_eq!(found.codes(), [""; 0]);
            assert!(found.modules().contains("M10"), "{:?}", found.undecided);
        });
    }
    cases.finish();
}

#[test]
fn an_ordered_value_keeps_its_type() {
    for lines in [
        "m: str = max(a, b)\nn: str = min(xs)",
        "k: str = max(q for q in xs)",
    ] {
        accepts(&format!(
            "fn f(a: str, b: str, xs: list[str]):\n{}",
            indented(lines)
        ));
    }
}

fn indented(lines: &str) -> String {
    lines.lines().map(|line| format!("    {line}\n")).collect()
}
