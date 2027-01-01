//! Aliases expand while distinct types require a conversion through their base.
//! @spec FR-3, NFR-2
mod occurrences;
mod semantics;
mod support;
use occurrences::types;
use semantics::{accepts, rejects};

#[test]
fn aliases_expand_to_canonical_types_at_uses() {
    types(
        "alias Size = Count\nalias Count = usize\nfn work(n: Size, i: isize, x: float):\n    a = «n»\n    b = «i»\n    c = «x»\n",
        &["u64", "i64", "f64"],
    );
    types(
        "type UserID = u64\ntype DeviceID = u64\nfn convert(x: UserID) -> DeviceID:\n    next = DeviceID(u64(«x»))\n    return «next»\n",
        &["UserID", "DeviceID"],
    );
}

#[test]
fn cycles_and_direct_nominal_conversions_are_rejected() {
    rejects("alias ‹A› = «A»\n", "M2004", &["A"]);
    rejects(
        "alias ‹A› = B\nalias ‹B› = C\nalias ‹C› = «A»\n",
        "M2004",
        &["A", "B", "C"],
    );
    rejects(
        "type UserID = u64\ntype DeviceID = u64\nfn convert(x: UserID) -> DeviceID = «DeviceID»(x)\n",
        "M2013",
        &["UserID", "DeviceID"],
    );
    accepts("alias Real = f32\nfn convert(x: int) -> Real = Real(x)\n");
}
