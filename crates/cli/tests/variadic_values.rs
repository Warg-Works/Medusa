//! M26.5.3: a function with a variadic or default parameter is checked as a value.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, left_to, within};
use semantics::accepts;

const VARIADIC: &str = "fn total(*xs: int) -> int = xs[0]\n";
const DEFAULTS: &str = "fn total(a: int = 1, b: int = 2) -> int = a\n";

#[test]
fn a_call_of_the_value_is_checked_like_a_call_of_the_name() {
    let mut cases = Cases::default();
    for head in [VARIADIC, DEFAULTS] {
        for marked in [
            "_ = total(«True»)",
            "h = total\n_ = h(«True»)",
            "h = total\n_ = h(1, «\"a\"»)",
        ] {
            let source = format!("{head}{}", function("", marked));
            cases.case(&source, || {
                within(&source, &["M2025"]);
            });
        }
        for lines in ["h = total\n_ = h(1, 2)", "h = total\nn: int = h(1)"] {
            let source = format!("{head}{}", function("", lines));
            cases.case(&source, || {
                assert_eq!(answer(&source).codes(), [""; 0], "{source}");
            });
        }
        let source = format!("{head}{}", function("", "h = total\ns: str = h(1)"));
        cases.case(&source, || {
            assert_eq!(answer(&source).codes(), ["M2030"], "{source}");
        });
    }
    let source = format!("{DEFAULTS}{}", function("", "h = total\n_ = h()"));
    cases.case(&source, || accepts(&source));
    cases.finish();
}

#[test]
fn a_place_that_asks_for_a_function_type_waits_for_overloads() {
    let mut cases = Cases::default();
    for head in [VARIADIC, DEFAULTS] {
        for lines in [
            "k: fn(int) -> int = total",
            "take(total)",
            "h = total\ntake(h)",
        ] {
            let source = format!(
                "{head}fn take(g: fn(int) -> int):\n    pass\n{}",
                function("", lines)
            );
            cases.case(&source, || left_to(&source, "M10"));
        }
    }
    cases.finish();
}
