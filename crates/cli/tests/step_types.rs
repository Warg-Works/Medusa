//! M26.16.2: a step may have any integer type (D-42).
//! @spec FR-3, FR-4
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, within};
use report::Source;
use semantics::{FILE, accepts};

const INTEGERS: [&str; 9] = ["int", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"];

/// The type of `i` at its use in a loop over this range.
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
fn every_integer_type_is_a_step_and_the_counter_keeps_the_type_of_the_bounds() {
    let mut cases = Cases::default();
    for step in INTEGERS {
        let params = format!("n: {step}, xs: list[int]");
        for (range, ty) in [("0 to 3 step n", "i64"), ("u8(0) to 3 step n", "u8")] {
            cases.case(format!("{step}: {range}"), || {
                assert_eq!(counter(&params, range).as_deref(), Some(ty));
            });
        }
        for lines in ["_ = xs[0 to 3 step n]", "_ = [i for i in 0 to 3 step n]"] {
            let source = function(&params, lines);
            cases.case(format!("{step}: {lines}"), || accepts(&source));
        }
    }
    cases.finish();
}

#[test]
fn a_negative_literal_step_counts_down_from_an_unsigned_bound() {
    assert_eq!(counter("n: u8", "n to 0 step -1").as_deref(), Some("u8"));
}

#[test]
fn a_step_that_is_no_integer_is_refused_and_so_is_a_zero_of_every_type() {
    let mut cases = Cases::default();
    for (head, lines) in [
        ("", "for i in 0 to 3 step «0.5»:\n    pass"),
        ("", "for i in 0 to 3 step «f32(1)»:\n    pass"),
        ("", "for i in 0 to 3 step «True»:\n    pass"),
        ("", "for i in 0 to 3 step «\"a\"»:\n    pass"),
        ("", "_ = xs[0 to 3 step «0.5»]"),
        ("", "_ = xs[0 to 3 step «True»]"),
    ] {
        let source = format!("{head}{}", function("xs: list[int]", lines));
        cases.case(lines, || {
            within(&source, &["M2018"]);
        });
    }
    for step in INTEGERS {
        for lines in [
            format!("for i in 0 to 3 step «{step}(0)»:\n    pass"),
            format!("_ = xs[0 to 3 step «{step}(0)»]"),
        ] {
            let source = function("xs: list[int]", &lines);
            cases.case(&lines, || {
                let value = within(&source, &["M2018"]);
                assert_eq!(value["message"], "The step of a range must not be 0");
            });
        }
        let named = format!(
            "Z: {step} = 0\n{}",
            function("xs: list[int]", "for i in 0 to 3 step Z:\n    pass")
        );
        cases.case(&named, || {
            assert_eq!(answer(&named).codes(), ["M2018"], "{named}");
        });
    }
    cases.finish();
}
