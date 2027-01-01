//! `break` and `continue` belong to a loop of the same body.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::at;
use semantics::accepts;

fn outside(marked: &str, jump: &str) {
    let found = at(marked, &["M2027"]);
    let words = found[0].words();
    assert!(words.contains(jump) && words.contains("loop"), "{words}");
}

#[test]
fn a_jump_without_a_loop_is_reported_at_its_keyword() {
    outside("fn f():\n    «break»\n", "break");
    outside("fn f():\n    «continue»\n", "continue");
    outside("fn f():\n    «break» 1\n", "break");
    outside(
        "fn f(flag: bool):\n    if flag:\n        «break»\n",
        "break",
    );
    outside(
        "fn f(n: int):\n    match n:\n        case 0:\n            «continue»\n        case _:\n            pass\n",
        "continue",
    );
    outside(
        "fn f():\n    loop:\n        w = fn():\n            «break»\n        break\n",
        "break",
    );
    outside(
        "fn f(flag: bool):\n    while flag:\n        w = fn():\n            «continue»\n",
        "continue",
    );
    outside(
        "fn f(flag: bool):\n    while flag:\n        pass\n    «continue»\n",
        "continue",
    );
}

#[test]
fn code_that_does_not_run_is_checked_as_well() {
    outside("fn f():\n    if False:\n        «break»\n", "break");
    outside("fn f():\n    return\n    «continue»\n", "continue");
}

#[test]
fn inside_a_loop_a_jump_is_right_below_other_blocks() {
    accepts("fn f(flag: bool):\n    loop:\n        if flag:\n            break\n");
    accepts(
        "fn f(n: int):\n    loop:\n        match n:\n            case 0:\n                break\n            case _:\n                continue\n",
    );
    accepts(
        "fn f(flag: bool):\n    while flag:\n        unsafe:\n            continue\n        unsafe:\n            break\n",
    );
    // Proof that the rule is there at all.
    outside("fn f():\n    unsafe:\n        «break»\n", "break");
}

#[test]
fn a_wrong_jump_ends_its_path_and_hides_no_later_error() {
    // No M2026 beside the jump.
    at("fn f() -> int:\n    «break»\n", &["M2027"]);
    at("fn f() -> int:\n    «continue»\n", &["M2027"]);
    at(
        "fn f():\n    «break»\nfn g():\n    x = «missing»\n",
        &["M2027", "M2002"],
    );
}
