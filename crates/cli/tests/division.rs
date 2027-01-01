//! Division distinguishes floor, truncation, remainder and IEEE special values.
//! @spec FR-4, NFR-2
mod semantics;
mod support;
use semantics::{accepts, body, rejects};

#[test]
fn slash_needs_a_float_operand_even_with_a_float_destination() {
    rejects(&body("x: f64 = 7 «/» 2"), "M2014", &["/"]);
    for op in ["//", "%"] {
        rejects(&body(&format!("x = 1.0 «{op}» 2.0")), "M2014", &[op]);
        rejects(&body(&format!("x = 1 «{op}» 0")), "M2015", &["0"]);
    }
    accepts(&body("a = f64(7) / 2\nb = 1.0 / 0.0\nc = 0.0 / 0.0"));
    accepts("fn f(n: int) -> int = 1 // n\n");
}

#[test]
fn a_representable_remainder_does_not_need_a_representable_quotient() {
    rejects(&body("x = i8(-128) «//» i8(-1)"), "M2012", &["i8"]);
    for (expr, answer) in [
        ("-7 // 2", -4),
        ("-7 % 2", 1),
        ("7 // -2", -4),
        ("7 % -2", -1),
        ("trunc_div(-7, 2)", -3),
        ("rem(-7, 2)", -1),
        ("i8(-128) % i8(-1)", 0),
    ] {
        accepts(&body(&format!("if {expr} != {answer}:\n    bad = 1 // 0")));
    }
    rejects(&body("if -7 % 2 == 1:\n    x = 1 «//» 0"), "M2015", &["0"]);
}
