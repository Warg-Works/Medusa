//! NUM04 requires the least lossless common type without changing bindings.
//! @spec FR-4, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{body, rejects};

#[test]
fn promote_only_when_one_least_type_exists() {
    for (a, b, result) in [
        ("i8", "u8", "i16"),
        ("i32", "f32", "f64"),
        ("f16", "bf16", "f32"),
        ("u8", "f16", "f16"),
        ("i128", "u64", "i128"),
        ("f32", "f32", "f32"),
    ] {
        types(
            &format!(
                "fn f(x: {a}, y: {b}):\n    «left» = x + y\n    «right» = y + x\n    print(«x», «y»)\n"
            ),
            &[result, result, a, b],
        );
    }
    types(
        &body("x: u8 = 1\n«a» = x + 2\ny: f32 = 1.0\n«b» = 2 + y"),
        &["u8", "f32"],
    );
}

#[test]
fn num04_names_both_sources_and_explains_precision_loss() {
    let error = rejects(
        &body("‹a›: i64 = 1\n‹b›: f32 = 2.0\nc = a «+» b"),
        "M2011",
        &["Adding i64 and f32 could lose precision"],
    );
    let cause = error["cause"].as_str().unwrap();
    assert!(cause.contains("f32") && cause.contains("i64"));
    for (a, b) in [("i64", "u64"), ("i64", "f64"), ("i128", "u128")] {
        rejects(
            &format!("fn f(‹x›: {a}, ‹y›: {b}):\n    n = x «+» y\n"),
            "M2011",
            &[a, b],
        );
    }
}
