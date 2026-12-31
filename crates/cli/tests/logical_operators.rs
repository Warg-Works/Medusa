//! Comparisons and Boolean operators evaluate only reachable operands.
//! @spec FR-4, NFR-2
mod semantics;
mod support;
use semantics::{accepts, body, rejects};

#[test]
fn integer_comparisons_are_mathematical_and_chains_stay_flat() {
    accepts(&body(
        "if not (i128(-1) < u128(340282366920938463463374607431768211455)):\n    fail = 1 // 0",
    ));
    accepts(&body(&format!("ok = 0{}", " <= 1".repeat(10000))));
    accepts(&body(&format!("ok = True{}", " and True".repeat(10000))));
    rejects(
        "fn f(‹a›: i64, ‹b›: f32) -> bool = a «<» b\n",
        "M2011",
        &["i64", "f32"],
    );
}

#[test]
fn short_circuit_suppresses_arithmetic_failure_but_keeps_type_checks() {
    accepts(&body(
        "a = False and 1 // 0 == 0\nb = True or 1 // 0 == 0\nc = 2 < 1 < 1 // 0",
    ));
    for expr in [
        "True and 1 «//» 0 == 0",
        "False or 1 «//» 0 == 0",
        "0 < 1 < 1 «//» 0",
    ] {
        rejects(&body(&format!("x = {expr}")), "M2015", &["0"]);
    }
    for expr in ["False «and» 1", "True «or» 0", "«not» 1"] {
        rejects(&body(&format!("x = {expr}")), "M2014", &["bool"]);
    }
}
