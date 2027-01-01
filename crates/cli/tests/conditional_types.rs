//! Only Boolean tests select arms and suppress unreachable arithmetic.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, body, rejects};

#[test]
fn every_condition_requires_bool() {
    for source in [
        "if «1»:\n    pass",
        "if False:\n    pass\nelif «2»:\n    pass",
        "while «0»:\n    pass",
        "x = 1 if «3» else 2",
    ] {
        rejects(&body(source), "M2032", &["bool"]);
    }
}

#[test]
fn selection_is_lazy_but_both_arms_have_to_type_check() {
    accepts("fn f(flag: bool) -> u8 = 255 if flag else 0\n");
    accepts(&body(
        "a = 1 if True else 1 // 0\nb = 1 // 0 if False else 2",
    ));
    rejects(&body("a = 1 «//» 0 if True else 2"), "M2015", &["0"]);
    rejects(&body("a = 1 if False else 2 «//» 0"), "M2015", &["0"]);
    rejects(&body("a = ‹1› if True else «False»"), "M2033", &["bool"]);
    rejects(&body("a = 1 if True else «unknown»"), "M2002", &["unknown"]);
}
