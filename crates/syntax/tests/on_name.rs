//! `on` is a variable wherever no place follows it, also at the start of a statement.
//! @spec FR-1

mod support;

use support::{parsed, statement};

#[test]
fn a_statement_can_begin_with_a_variable_called_on() {
    for text in [
        "@ is b",
        "@ is not b",
        "@ in c",
        "@ not in c",
        "@ and b",
        "@ or b",
        "@ to c",
        "@ to+ c",
        "@ if a else b",
        "@ = 1",
        "@ + b",
    ] {
        assert_eq!(
            statement(&text.replace('@', "on")),
            statement(&text.replace('@', "name")).replace("name", "on"),
            "{text}"
        );
    }
}

#[test]
fn a_place_after_on_stays_a_block() {
    assert_eq!(
        statement("on gpu:\n    pass"),
        "(Scope on (Path gpu) (Suite : (Pass pass)))"
    );
    assert_eq!(
        statement("on gpu[0]:\n    pass"),
        "(Scope on (Chain (Path gpu) (Brackets [ 0 ])) (Suite : (Pass pass)))"
    );
}

#[test]
fn on_for_keeps_its_error() {
    assert!(parsed(&support::in_function("on for:\n    pass")).has_errors());
}
