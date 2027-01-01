//! The arms of a match are paths of their own.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::{at, related};
use semantics::{accepts, rejects};

#[test]
fn each_arm_starts_from_the_types_before_the_match() {
    accepts(
        "fn g(n: int):\n    pass\nfn f(flag: bool):\n    n = 1\n    match flag:\n        case True:\n            n = f32(n)\n            return\n        case _:\n            g(n)\n    g(n)\n",
    );
    accepts(
        "fn g(n: f32):\n    pass\nfn f(flag: bool):\n    n = 1\n    match flag:\n        case True:\n            n = f32(n)\n        case _:\n            n = f32(n)\n    g(n)\n",
    );
}

#[test]
fn arms_that_go_on_have_to_agree() {
    let told = related(
        "fn f(flag: bool):\n    ‹n› = 1\n    «match» flag:\n        case True:\n            ‹n› = f32(n)\n        case _:\n            pass\n",
        "M2031",
    );
    assert!(told.words().contains('n'));
    related(
        "fn f(flag: bool):\n    n = 1\n    «match» flag:\n        case True:\n            ‹n› = i8(n)\n        case _:\n            ‹n› = i16(n)\n",
        "M2031",
    );
}

#[test]
fn an_arm_that_leaves_does_not_count_and_its_jump_belongs_to_the_loop() {
    for leave in ["return", "panic(\"a\")", "assert(False)"] {
        accepts(&format!(
            "fn g(n: int):\n    pass\nfn f(flag: bool):\n    n = 1\n    match flag:\n        case True:\n            n = f32(n)\n            {leave}\n        case _:\n            pass\n    g(n)\n"
        ));
    }
    accepts(
        "fn g(n: f32):\n    pass\nfn f(flag: bool):\n    n = 1\n    loop:\n        match flag:\n            case True:\n                n = f32(n)\n                break\n            case _:\n                n = f32(n)\n                break\n    g(n)\n",
    );
    accepts(
        "fn g(n: int):\n    pass\nfn f(flag: bool):\n    n = 1\n    loop:\n        match flag:\n            case True:\n                n = f32(n)\n                n = int(n, mode=round)\n                continue\n            case _:\n                break\n    g(n)\n",
    );
    related(
        "fn f(flag: bool):\n    ‹n› = 1\n    «loop»:\n        match flag:\n            case True:\n                ‹n› = f32(n)\n                break\n            case _:\n                break\n",
        "M2031",
    );
    related(
        "fn f(flag: bool):\n    ‹n› = 1\n    «while» flag:\n        match flag:\n            case True:\n                ‹n› = f32(n)\n                continue\n            case _:\n                pass\n",
        "M2031",
    );
}

#[test]
fn returns_in_arms_meet_the_result_and_every_match_is_complete() {
    rejects(
        "fn f(flag: bool) -> ‹int›:\n    match flag:\n        case True:\n            return «True»\n        case _:\n            return 0\n",
        "M2026",
        &["bool"],
    );
    accepts(
        "fn f(flag: bool) -> int:\n    match flag:\n        case True:\n            return 1\n        case _:\n            return 0\n",
    );
    // One that is not complete is rejected in a later module, and only there.
    accepts("fn f(n: int) -> int:\n    match n:\n        case 0:\n            return 1\n");
    related(
        "fn «f»(flag: bool) -> ‹int›:\n    match flag:\n        case True:\n            return 1\n        case _:\n            pass\n",
        "M2026",
    );
}

#[test]
fn value_arms_agree_like_other_values() {
    accepts(
        "fn g(n: u8):\n    pass\nfn f(flag: bool, x: u8):\n    y = match flag:\n        case True => x\n        case _ => 0\n    g(y)\n",
    );
    accepts(
        "fn g(n: u8):\n    pass\nfn f(flag: bool, x: u8):\n    y = match flag:\n        case True => 0\n        case _ => x\n    g(y)\n",
    );
    accepts(
        "fn f(flag: bool) -> int:\n    y = match flag:\n        case True => 1\n        case _ => panic(\"a\")\n    return y\n",
    );
    at(
        "fn f(flag: bool):\n    y = match flag:\n        case True => 1\n        case _ => «True»\n",
        &["M2033"],
    );
    at(
        "fn f(flag: bool, x: u8):\n    y = match flag:\n        case True => x\n        case _ => «300»\n",
        &["M2010"],
    );
}

#[test]
fn names_of_a_pattern_are_known_in_the_arm_and_its_guard() {
    accepts(
        "fn g(n: int) -> bool = True\nfn f(x: int):\n    match x:\n        case v if g(v):\n            y: int = v\n        case v:\n            g(v)\n",
    );
    accepts(
        "fn f(pair: tuple[int, str]):\n    match pair:\n        case (a, b) if a > 0:\n            print(a, b)\n        case _:\n            pass\n",
    );
    rejects(
        "fn g(‹n›: str):\n    pass\nfn f(x: int):\n    match x:\n        case v:\n            g(«v»)\n",
        "M2025",
        &["str"],
    );
    rejects(
        "fn g(‹n›: str) -> bool = True\nfn f(x: int):\n    match x:\n        case v if g(«v»):\n            pass\n        case _:\n            pass\n",
        "M2025",
        &["str"],
    );
}
