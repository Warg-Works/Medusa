//! Unused signatures still require valid names, order and pure defaults.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, rejects};

#[test]
fn declaration_checks_do_not_wait_for_a_caller() {
    accepts(
        "fn f(read a: int, write b: int, owned c: int, copy d: int = 2 + 3, *, last: bool):\n    pass\n",
    );
    rejects("fn f(‹x›: int, «x»: bool):\n    pass\n", "M2003", &["x"]);
    rejects(
        "fn f(‹a›: int = 1, «b»: bool):\n    pass\n",
        "M2022",
        &["b"],
    );
    rejects(
        "fn f(‹n›: int = «True»):\n    pass\n",
        "M2023",
        &["int", "bool"],
    );
    rejects("fn f(‹x›: unit = «print(1)»):\n    pass\n", "M2023", &["x"]);
    rejects("fn f(a: int, ‹b›: int = «a»):\n    pass\n", "M2023", &["b"]);
}

#[test]
fn parameter_type_annotations_are_required_by_the_grammar() {
    rejects("fn f(x«)»:\n    pass\n", "M1012", &[]);
}
