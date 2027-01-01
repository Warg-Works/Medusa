//! A direct successful conversion changes only a mutable local.
//! @spec FR-3, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{accepts, body, rejects};

#[test]
fn the_rhs_reads_the_old_value_and_the_continuation_reads_the_new_one() {
    types(
        &body(
            "«num»: int = 7\nnum = f32(«num»)\nnum = «num» + 0.5\nnum = i32(«num», mode=round)\nx = «num»",
        ),
        &["i64", "i64", "f32", "f32", "i32"],
    );
    types(
        "fn convert(x: int):\n    n = x\n    attempt = u8.try_from(«n»)\n    original = «n»\n    n = u8(«n»)\n    converted = «n»\n",
        &["i64", "i64", "i64", "u8"],
    );
    accepts(&body("count: u8 = 1\ncount += 1"));
}

#[test]
fn indirect_conversions_and_fixed_places_do_not_retype() {
    for rhs in ["True", "f32(n) + 0.5", "f32(1) if flag else f32(2)"] {
        rejects(
            &format!("fn f(flag: bool):\n    ‹n› = 1\n    «n» = {rhs}\n"),
            "M2030",
            &["n"],
        );
    }
    rejects(&body("‹n›: i8 = 1\n«n» += i16(2)"), "M2030", &["n"]);
    rejects("fn f(write ‹x›: int):\n    «x» = f32(x)\n", "M2030", &["x"]);
    rejects(&body("‹xs› = [1, 2]\n«xs[0]» = f32(xs[0])"), "M2030", &[]);
    rejects(
        "record Point:\n    ‹x›: int\nfn f(write p: Point):\n    «p.x» = f32(p.x)\n",
        "M2030",
        &["x"],
    );
}
