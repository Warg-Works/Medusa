//! TYP01 compares the origins on surviving paths at the owning if.
//! @spec FR-3, NFR-2
mod semantics;
mod support;
use semantics::{accepts, rejects};

#[test]
fn typ01_reports_both_type_origins_even_without_a_later_read() {
    let error = rejects(
        "fn choose(flag: bool):\n    ‹num› = 7\n    «if» flag:\n        ‹num› = f32(num)\n",
        "M2031",
        &["num has different types after this if"],
    );
    assert_eq!(error["related"][0]["label"], "int on this path");
    assert_eq!(error["related"][1]["label"], "f32 on this path");
    assert!(!error["help"].as_array().unwrap().is_empty());
    rejects(
        "fn f(flag: bool):\n    n = 7\n    «if» flag:\n        ‹n› = i8(n)\n    else:\n        ‹n› = i16(n)\n",
        "M2031",
        &["n"],
    );
    rejects(
        "fn f(flag: bool):\n    ‹n› = 7\n    «if» flag:\n        pass\n    else:\n        ‹n› = i8(n)\n",
        "M2031",
        &["n"],
    );
}

#[test]
fn identical_types_terminated_paths_and_expired_locals_do_not_conflict() {
    accepts(
        "fn same(flag: bool) -> f32:\n    n = 1\n    if flag:\n        n = f32(n)\n    else:\n        n = f32(2)\n    return n\n",
    );
    for exit in ["return", "loop:\n            continue"] {
        accepts(&format!(
            "fn f(flag: bool):\n    n = 1\n    if flag:\n        n = f32(n)\n        {exit}\n    x: int = n\n"
        ));
    }
    accepts(
        "fn f(flag: bool):\n    n = 1\n    if False:\n        n = f32(n)\n    if flag:\n        a = 1\n    else:\n        a = True\n    x: int = n\n",
    );
}
