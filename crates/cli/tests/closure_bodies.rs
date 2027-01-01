//! A closure has a body of its own, and what it captures keeps its type.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::{at, related};
use semantics::{accepts, rejects};

#[test]
fn captured_storage_keeps_its_type() {
    related(
        "fn f():\n    ‹n› = 1\n    w = fn():\n        «n» = f32(n)\n",
        "M2030",
    );
    // With a declared result.
    related(
        "fn f():\n    ‹n› = 1\n    w = fn() -> unit:\n        «n» = f32(n)\n",
        "M2030",
    );
    // A closure inside a closure, and below a condition.
    related(
        "fn f():\n    ‹n› = 1\n    w = fn():\n        v = fn():\n            «n» = f32(n)\n",
        "M2030",
    );
    related(
        "fn f(flag: bool):\n    ‹n› = 1\n    w = fn():\n        if flag:\n            «n» = f32(n)\n",
        "M2030",
    );
    // Outside it stays an int, and there is no second message.
    at(
        "fn g(a: int):\n    pass\nfn f() -> int:\n    n = 1\n    w = fn():\n        «n» = f32(n)\n    g(n)\n    return n\n",
        &["M2030"],
    );
}

#[test]
fn an_arrow_closure_writes_no_captured_type_either() {
    // An arrow closure holds an expression, so it can only read what it captures.
    accepts("fn g(a: int):\n    pass\nfn f():\n    n = 1\n    w = () => f32(n)\n    g(n)\n");
    rejects(
        "fn f():\n    n = 1\n    w = () => «missing» + n\n",
        "M2002",
        &["missing"],
    );
}

#[test]
fn a_closure_can_write_its_captures_and_retype_its_own_locals() {
    accepts(
        "fn g(a: f32):\n    pass\nfn f():\n    n = 1\n    w = fn():\n        n = n + 1\n        m: int = 1\n        m = f32(m)\n        g(m)\n",
    );
    // Proof that the capture is held.
    related(
        "fn f():\n    ‹n› = 1\n    w = fn():\n        m: int = 1\n        m = f32(m)\n        «n» = f32(n)\n",
        "M2030",
    );
}

#[test]
fn a_declared_result_is_a_contract() {
    rejects(
        "fn f():\n    w = fn() -> ‹int›:\n        return «True»\n",
        "M2026",
        &["bool"],
    );
    for body in ["pass", "if False:\n            return 1"] {
        let source = format!("fn f():\n    w = fn() -> int:\n        {body}\n");
        let found = findings::report(&source, 1);
        assert_eq!(found[0].code(), "M2026", "{source}");
        assert_eq!(found[0].related, ["int"], "{source}");
    }
    accepts("fn f():\n    w = fn() -> int:\n        return 1\n");
}

#[test]
fn without_a_declared_result_nothing_is_demanded() {
    accepts("fn f():\n    w = fn():\n        return True\n");
    accepts(
        "fn f(flag: bool):\n    w = fn():\n        if flag:\n            return 1\n        return True\n",
    );
    // Proof that a declared one is demanded.
    rejects(
        "fn f():\n    w = fn() -> ‹bool›:\n        return «1»\n",
        "M2026",
        &["bool"],
    );
}

#[test]
fn a_return_inside_never_ends_the_function_around_it() {
    related(
        "fn «f»() -> ‹int›:\n    w = fn() -> int:\n        return 1\n",
        "M2026",
    );
    related(
        "fn «f»() -> ‹int›:\n    w = fn():\n        return 1\n",
        "M2026",
    );
    accepts("fn f() -> int:\n    w = fn():\n        return True\n    return 1\n");
    accepts("fn f() -> int:\n    w = fn() -> bool:\n        return True\n    return 1\n");
}

#[test]
fn what_a_closure_holds_is_checked_once() {
    at(
        "fn f(flag: bool):\n    while flag:\n        w = fn():\n            x = «missing»\n",
        &["M2002"],
    );
    at(
        "fn f():\n    w = fn():\n        x = u8(255) «+» 1\n    v = fn():\n        y = «other»\n",
        &["M2012", "M2002"],
    );
    at("fn f():\n    w = fn():\n        «break»\n", &["M2027"]);
}
