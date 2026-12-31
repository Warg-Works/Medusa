//! Conversions use the selected mode and direct literals round just once.
//! @spec FR-4, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{accepts, body, rejects};

#[test]
fn dynamic_checks_and_exact_results_are_distinct() {
    accepts(
        "fn cast(x: f32, n: int):\n    y = i32(x, mode=floor)\n    b = u8(n)\n    z = i32.try_from(x)\n",
    );
    types(
        &body(
            "«a» = f32.try_from(0.1)\n«b» = u8.try_from(256)\n«c» = i8(42.0)\nfloor = 4\n«d» = floor",
        ),
        &[
            "result[f32, ConversionError]",
            "result[u8, ConversionError]",
            "i8",
            "i64",
        ],
    );
    rejects("fn cast(x: f32) -> int = «int»(x)\n", "M2013", &["mode"]);
    for args in [
        "256",
        "-1",
        "1.25",
        "1.25, mode=saturate",
        "2.0, mode=wrap",
        "255.6, mode=round",
        "1.0 / 0.0, mode=saturate",
        "0.0 / 0.0, mode=floor",
    ] {
        rejects(&body(&format!("x = «u8»({args})")), "M2013", &["u8"]);
    }
}

#[test]
fn known_conversions_select_the_right_branch() {
    // A wrong result reaches a statically overflowing sum.
    for condition in [
        "u8(254.5, mode=round) == 254",
        "i8(-1.5, mode=round) == -2",
        "i8(-1.2, mode=floor) == -2",
        "i8(-1.2, mode=ceil) == -1",
        "i8(-1.9, mode=truncate) == -1",
        "u8(-1, mode=wrap) == 255",
        "i8(128, mode=wrap) == -128",
        "u8(999, mode=saturate) == 255",
        "f32(16777219) == 16777220.0",
        "f32(1.00000005960464477539062500001) > 1.0",
        "1.0 / f64(f32(-0.0)) < 0.0",
    ] {
        accepts(&body(&format!(
            "if not ({condition}):\n    bad = u8(255) + u8(1)"
        )));
    }
    rejects(
        &body("if i8(-1.2, mode=floor) == -2:\n    bad = u8(255) «+» u8(1)"),
        "M2012",
        &["255"],
    );
}
