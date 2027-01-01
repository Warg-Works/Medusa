//! Loop headers and exits compare only the edges that reach them.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, rejects};

#[test]
fn every_back_edge_and_possible_zero_iteration_exit_must_agree() {
    for tail in ["", "        continue\n", "        break\n"] {
        rejects(
            &format!(
                "fn f(flag: bool):\n    ‹n› = 1\n    «while» flag:\n        ‹n› = f32(n)\n{tail}"
            ),
            "M2031",
            &["n"],
        );
    }
    rejects(
        "fn f(xs: list[int]):\n    ‹n› = 1\n    «for» item in xs:\n        ‹n› = f32(n)\n        continue\n",
        "M2031",
        &["n"],
    );
    rejects(
        "fn f(flag: bool):\n    ‹n› = 1\n    «loop»:\n        if flag:\n            break\n        ‹n› = f32(n)\n        break\n",
        "M2031",
        &["n"],
    );
}

#[test]
fn value_breaks_agree_and_an_inner_break_belongs_to_its_own_loop() {
    rejects(
        "fn f(flag: bool):\n    value = «loop»:\n        if flag:\n            break ‹1›\n        break ‹False›\n",
        "M2031",
        &["bool"],
    );
    accepts(
        "fn f(flag: bool) -> int:\n    value = loop:\n        loop:\n            break\n        if flag:\n            break 1\n        break 2\n    return value\n",
    );
    accepts(
        "fn f() -> f32:\n    n = 1\n    loop:\n        n = f32(n)\n        break\n    return n\n",
    );
    accepts(
        "fn f(flag: bool):\n    n = 1\n    while flag:\n        n = f32(n)\n        n = int(n, mode=round)\n        continue\n    while False:\n        n = f32(n)\n    x: int = n\n",
    );
}
