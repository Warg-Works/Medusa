//! Signed endpoints, radix and context determine the type before defaulting.
//! @spec FR-4, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{accepts, body, rejects};

#[test]
fn every_integer_endpoint_and_its_first_outside_neighbor() {
    for bits in [8, 16, 32, 64, 128] {
        let half = 1_u128 << (bits - 1);
        let max = half - 1;
        let unsigned = u128::MAX >> (128 - bits);
        accepts(&body(&format!(
            "low: i{bits} = -{half}\nhigh: i{bits} = {max}\nlast: u{bits} = {unsigned}"
        )));
        let beyond = unsigned
            .checked_add(1)
            .map(|n| n.to_string())
            .unwrap_or_else(|| "340282366920938463463374607431768211456".into());
        for (ty, n) in [
            (format!("i{bits}"), half.to_string()),
            (format!("i{bits}"), format!("-{}", half + 1)),
            (format!("u{bits}"), beyond),
            (format!("u{bits}"), "-1".into()),
        ] {
            rejects(&body(&format!("x: {ty} = «{n}»")), "M2010", &[&ty]);
        }
    }
}

#[test]
fn exact_spelling_survives_until_context_is_known() {
    types(
        &body(
            "a = «0xF_F»\nb = «0.5»\nc: u8 = «0b1111_1111»\nd: i16 = «0o777»\ne: f16 = «0.1»\nf: bf16 = «0.1»\ng: f32 = «1e-3»\nh: f64 = «0.1»",
        ),
        &["i64", "f64", "u8", "i16", "f16", "bf16", "f32", "f64"],
    );
    accepts(&body(
        "x = u128(340282366920938463463374607431768211455)\ny = f32(16777217)\nz: f32 = 1e-999999999999999",
    ));
    for (ty, n) in [
        ("f32", "16777217"),
        ("f16", "1e10000000000000"),
        ("int", "1.0"),
        ("u8", "0x100"),
    ] {
        rejects(&body(&format!("x: {ty} = «{n}»")), "M2010", &[]);
    }
}
