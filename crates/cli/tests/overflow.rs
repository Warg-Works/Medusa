//! NUM01 checks each reachable operation in its own width.
//! @spec FR-4, NFR-2
mod semantics;
mod support;
use semantics::{accepts, body, rejects};

#[test]
fn num01_reports_the_first_failing_operation() {
    let error = rejects(
        &body("x = u8(255) «+» u8(1)"),
        "M2012",
        &["255 + 1 exceeds the u8 maximum of 255"],
    );
    assert_eq!(error["message"], "255 + 1 exceeds the u8 maximum of 255");
    for expr in [
        "u8(0) «-» u8(1)",
        "i8(64) «*» i8(2)",
        "«-»i8(-128)",
        "(i8(127) «+» i8(1)) - i8(1)",
        "u128(340282366920938463463374607431768211455) «+» u128(1)",
    ] {
        rejects(&body(&format!("x = {expr}")), "M2012", &[]);
    }
}

#[test]
fn dynamic_or_unreachable_arithmetic_does_not_fail_the_check() {
    accepts(
        "fn inc(x: u8) -> u8 = x + 1\nfn main():\n    if False:\n        x = u8(255) + u8(1)\n",
    );
    accepts(&body("x = i8(-127) - i8(1)\ny = u8(254) + u8(1)"));
    for (name, a, b) in [("add", "255", "1"), ("sub", "0", "1"), ("mul", "128", "2")] {
        for mode in ["checked", "wrapping", "saturating"] {
            accepts(&body(&format!("x = {mode}.{name}(u8({a}), u8({b}))")));
        }
    }
    accepts(&body(
        "if wrapping.add(u8(255), u8(1)) != 0 or saturating.add(u8(255), u8(1)) != 255:\n    fail = i8(127) + i8(1)",
    ));
}
