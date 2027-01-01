//! M26.4.2: a range takes the type of its bounds, and a step is a signed, nonzero integer.
//! @spec FR-3, FR-4, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, help, within, words};
use report::Source;
use semantics::{FILE, accepts};
use std::path::Path;

/// The type at the use of `i` in the loop over this range.
fn counter(params: &str, range: &str) -> Option<String> {
    let text = function(params, &format!("for i in {range}:\n    _ = i"));
    let source = Source::new(FILE, &text);
    let checked = check::check(&source, &syntax::parse(&source));
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, [""; 0], "{text}");
    let at = text.rfind('i').unwrap();
    checked.type_at(at as u32).map(str::to_owned)
}

#[test]
fn the_counter_has_the_type_of_the_bounds() {
    let mut cases = Cases::default();
    for (params, range, ty) in [
        ("n: i32", "0 to n", "i32"),
        ("n: i32", "n to 0 step -1", "i32"),
        ("", "i32(0) to 3", "i32"),
        ("", "0 to i32(3)", "i32"),
        ("a: i32, b: i64", "a to b", "i64"),
        ("a: i8, b: u8", "a to b", "i16"),
        ("a: i32, b: u32", "a to b", "i64"),
        ("a: u8, b: u8", "a to+ b", "u8"),
        ("n: u8", "n to 0 step -1", "u8"),
        ("", "0 to 3", "i64"),
        ("", "0 to 10 step -2", "i64"),
    ] {
        cases.case(format!("{params}: {range}"), || {
            assert_eq!(counter(params, range).as_deref(), Some(ty));
        });
    }
    let comprehension = "fn f(n: i32) -> list[i32]:\n    return [i for i in 0 to n]\n";
    cases.case(comprehension, || accepts(comprehension));
    cases.finish();
}

#[test]
fn bounds_without_a_common_type_are_refused_like_a_sum() {
    let sum = answer(&function("a: i64, b: u64", "_ = a + b"));
    assert_eq!(sum.messages.len(), 1);
    let source = function("a: i64, b: u64", "for i in a to b:\n    pass");
    assert_eq!(answer(&source).codes(), sum.codes(), "{source}");
}

#[test]
fn a_literal_bound_has_to_fit_the_other_one() {
    let mut cases = Cases::default();
    for (range, literal) in [
        ("n to «300»", "300"),
        ("«300» to n", "300"),
        ("«-1» to n", "-1"),
    ] {
        let source = function("n: u8", &format!("for i in {range}:\n    pass"));
        cases.case(literal, || {
            within(&source, &["M2010"]);
        });
    }
    cases.finish();
}

#[test]
fn a_step_that_is_zero_is_refused_at_the_step() {
    let mut cases = Cases::default();
    for (head, lines) in [
        ("", "for i in 0 to 10 step «0»:\n    pass"),
        ("", "for i in 0 to 10 step «1 - 1»:\n    pass"),
        ("Z = 0\n", "for i in 0 to 10 step «Z»:\n    pass"),
        ("", "for i in n to 0 step «0»:\n    pass"),
        ("", "_ = [i for i in 0 to 10 step «0»]"),
        ("", "_ = xs[0 to 3 step «0»]"),
    ] {
        let source = format!("{head}{}", function("n: int, xs: list[int]", lines));
        cases.case(lines, || {
            let value = within(&source, &["M2018"]);
            assert_eq!(value["message"], "The step of a range must not be 0");
        });
    }
    cases.finish();
}

#[test]
fn a_bound_or_step_that_is_no_integer_is_refused() {
    let mut cases = Cases::default();
    for (range, said) in [
        ("0 to «2.5»", "A range needs integer bounds, found f64"),
        ("«0.5» to 3", "A range needs integer bounds, found f64"),
        ("0 to «\"a\"»", "A range needs integer bounds, found str"),
        (
            "0 to 10 step «0.5»",
            "A range needs an integer step, found f64",
        ),
    ] {
        let source = function("", &format!("for i in {range}:\n    pass"));
        cases.case(range, || {
            let value = within(&source, &["M2018"]);
            assert_eq!(value["message"], said);
            if said.contains("f64") {
                assert_eq!(
                    help(&value),
                    ["Use linspace for floating values."],
                    "{}",
                    words(&value)
                );
            }
        });
    }
    // The same in a slice, as today.
    for range in ["0 to «2.5»", "0 to 2 step «0.5»"] {
        let source = function("xs: list[int]", &format!("_ = xs[{range}]"));
        cases.case(format!("slice {range}"), || {
            within(&source, &["M2018"]);
        });
    }
    cases.finish();
}

#[test]
fn the_catalog_says_that_the_code_is_about_ranges_too() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../report/codes.toml");
    let catalog = std::fs::read_to_string(path).unwrap();
    let entry = catalog.split("[M2018]\n").nth(1).unwrap();
    let meaning = entry
        .lines()
        .find(|line| line.starts_with("meaning = "))
        .unwrap();
    assert!(meaning.contains("range"), "{meaning}");
}
