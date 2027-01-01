//! Uses see the nearest living binding, including in shadowing initializers.
//! @spec FR-3, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::{lookup, types};
use semantics::{body, rejects};

#[test]
fn assignment_searches_outward_but_annotated_locals_expire() {
    types(
        "fn run(value: int, flag: bool):\n    # é\n    if flag:\n        value: f32 = f32(«value»)\n        a = «value»\n    b = «value»\n",
        &["i64", "f32", "i64"],
    );
    types(&body("x = 1\nif True:\n    x = f32(x)\ny = «x»"), &["f32"]);
    types(
        "fn run(xs: list[bool]):\n    item = 1\n    for item in xs:\n        a = «item»\n    b = «item»\n",
        &["bool", "i64"],
    );
}

#[test]
fn duplicate_and_expired_bindings_are_not_new_values() {
    rejects(&body("‹a› = 0\n«a»: bool = True"), "M2003", &["a"]);
    rejects(
        "‹LIMIT› = 3\nfn run():\n    «LIMIT»: int = 4\n",
        "M2003",
        &["LIMIT"],
    );
    rejects(
        &body("if True:\n    inside = 1\nx = «inside»"),
        "M2002",
        &["inside"],
    );
    lookup(&body("x = «lost»\ny = «x»"), &["", ""], &["M2002"]);
}
