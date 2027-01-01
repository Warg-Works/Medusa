//! An empty constant list is as protected as any other constant.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::{at, related};
use semantics::accepts;

const HELPERS: &str = "fn less(a: int, b: int) -> bool = a < b\nfn ints(a: list[int]):\n    pass\n";

const OPEN: &str = "‹XS› = []";

const METHODS: [&str; 12] = [
    "insert(0, 1)",
    "pop()",
    "remove(0)",
    "replace(0, 1)",
    "swap(0, 1)",
    "extend([1])",
    "clear()",
    "reverse()",
    "sort()",
    "sort_by(less)",
    "reserve(1)",
    "try_reserve(1)",
];

fn rejected(declaration: &str, write: &str) {
    let found = related(
        &format!("{HELPERS}fn f():\n    {declaration}\n    {write}\n"),
        "M2001",
    );
    assert_eq!(found.at, "XS", "{write}");
}

#[test]
fn the_first_write_to_an_open_constant_is_rejected() {
    rejected(OPEN, "«XS».append(1)");
    rejected(OPEN, "«XS»[0] = 1");
    rejected(OPEN, "«XS»[0].append(1)");
}

#[test]
fn every_writing_method_of_a_list_is_rejected() {
    for call in METHODS {
        rejected(OPEN, &format!("«XS».{call}"));
    }
}

#[test]
fn a_written_constant_rejects_the_same_writes() {
    for call in METHODS {
        rejected("‹XS›: list[int] = []", &format!("«XS».{call}"));
    }
}

#[test]
fn reading_it_in_a_place_that_asks_for_a_list_settles_it() {
    accepts(&format!("{HELPERS}fn f():\n    XS = []\n    ints(XS)\n"));
    at(
        &format!("{HELPERS}fn f():\n    XS = []\n    ints(XS)\n    «XS».append(1)\n"),
        &["M2001"],
    );
    // No second message, and no missing type beside the rejected write.
    at(
        &format!(
            "{HELPERS}fn f():\n    XS = []\n    «XS».append(1)\n    «XS».append(True)\n    ints(XS)\n"
        ),
        &["M2001", "M2001"],
    );
}
