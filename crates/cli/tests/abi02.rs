//! A dropped guard and a detached access are refused, and nothing is published.
//! @spec FR-35 (ABI02), NFR-2

mod support;

use support::expect_caught;

#[test]
fn a_dropped_guard_is_refused() {
    expect_caught(
        "drop-guard:pick#0/g0",
        "M6002",
        3,
        &["pick#0/g0", "thin.dusa:2:12"],
    );
}

#[test]
fn an_access_that_its_guard_no_longer_protects_is_refused() {
    expect_caught(
        "detach-access:pick#0/a0",
        "M6002",
        3,
        &["pick#0/a0", "pick#0/g0", "thin.dusa:2:12"],
    );
}
