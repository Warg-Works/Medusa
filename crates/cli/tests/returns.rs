//! Every reachable exit must satisfy the declared return contract.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, rejects};

#[test]
fn unit_and_non_unit_paths_are_distinct() {
    accepts("fn nothing():\n    return\nfn other() -> unit:\n    pass\nfn number() -> int = 3\n");
    accepts(
        "fn choose(flag: bool) -> bool:\n    if flag:\n        return True\n    else:\n        loop:\n            continue\n",
    );
    accepts("fn certain() -> int:\n    if True:\n        return 1\n");
    accepts("fn recurse() -> int = recurse()\n");
}

#[test]
fn wrong_results_and_fallthrough_point_back_to_the_signature() {
    rejects("fn f() -> ‹int› = «True»\n", "M2026", &["int", "bool"]);
    rejects("fn f() -> ‹bool›:\n    return «1»\n", "M2026", &["bool"]);
    rejects("fn f() -> ‹int›:\n    «return»\n", "M2026", &["int"]);
    rejects("fn ‹f›() = «42»\n", "M2026", &["unit"]);
    rejects(
        "fn «f»(flag: bool) -> ‹int›:\n    if flag:\n        return 1\n",
        "M2026",
        &["int"],
    );
}
