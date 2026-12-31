//! Shifts and powers keep their width and reject impossible counts.
//! @spec FR-4, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{accepts, body, rejects};

#[test]
fn check_counts_at_the_width_of_the_left_operand() {
    for expr in [
        "u8(1) «<<» 8",
        "i8(1) «>>» 8",
        "u8(1) «<<» -1",
        "i128(1) «>>» 128",
    ] {
        rejects(&body(&format!("x = {expr}")), "M2016", &[]);
    }
    rejects(&body("x = u8(2) «<<» 7"), "M2012", &["u8"]);
    for expr in [
        "1.0 «&» 1",
        "True «|» False",
        "1 «^» 0.5",
        "«~»1.0",
        "1 «<<» 1.0",
    ] {
        rejects(&body(&format!("x = {expr}")), "M2014", &[]);
    }
    accepts(&body(
        "if i8(-2) >> 1 != -1 or u8(255) >> 7 != 1 or ~u8(0) != 255:\n    bad = 1 // 0",
    ));
}

#[test]
fn integer_powers_have_bounded_work_and_floating_ones_promote() {
    types(
        &body("«a» = u8(2) ** i64(7)\n«b» = f32(2) ** i32(3)\n«c» = u8(1) << 7"),
        &["u8", "f64", "u8"],
    );
    accepts(&body(
        "if 0 ** 0 != 1 or 1 ** 9223372036854775807 != 1:\n    bad = 1 // 0",
    ));
    accepts("fn power(x: i8, n: int) -> i8 = x ** n\n");
    rejects(&body("x = 2 «**» -1"), "M2017", &[]);
    for power in ["8", "9223372036854775807"] {
        rejects(&body(&format!("x = u8(2) «**» {power}")), "M2012", &["u8"]);
    }
}
