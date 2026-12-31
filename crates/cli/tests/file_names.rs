//! File headers are visible before, during and after their bodies.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, rejects};

#[test]
fn calls_can_point_forward_or_back_to_the_enclosing_function() {
    accepts(
        "fn first(x: int) -> int = later(x)\nfn later(x: int) -> int = first(x)\nfn again() -> bool = again()\n",
    );
    accepts("fn size(x: int) -> int = x\nfn size(x: bool) -> bool = x\n");
}

#[test]
fn the_first_definition_survives_and_only_missing_uses_are_unresolved() {
    rejects(
        "fn get() -> int = «total»\n",
        "M2002",
        &["Unknown name total"],
    );
    rejects(
        "fn ‹get›() -> int = 1\nfn «get»() -> bool = True\nfn kept() -> int = get()\n",
        "M2003",
        &["get"],
    );
    rejects(
        "fn ‹f›(x: int) -> int = x\nfn «f»(x: i64) -> i64 = x\n",
        "M2003",
        &["f"],
    );
    rejects("fn f(x: «Absent»):\n    pass\n", "M2002", &["Absent"]);
}
