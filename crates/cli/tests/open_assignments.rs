//! An assignment cannot replace what an open binding will be.
//! @spec FR-3, NFR-2
mod findings;
mod occurrences;
mod semantics;
mod support;
use findings::{at, related, report};
use occurrences::types;
use semantics::{accepts, body, rejects};

const HELPERS: &str = "fn ints(a: list[int]):\n    pass\nfn text(a: str):\n    pass\n";

#[test]
fn a_value_that_is_no_list_does_not_replace_an_open_one() {
    at(
        "fn f():\n    x = []\n    «x» = True\n    x.append(1)\n",
        &["M2030"],
    );
    at(
        "fn f():\n    x = []\n    y = x[0]\n    «y» = True\n    x.append(1)\n",
        &["M2030"],
    );
}

#[test]
fn a_list_value_is_evidence_and_an_empty_one_is_none() {
    accepts(&format!(
        "{HELPERS}fn f():\n    x = []\n    x = [1]\n    ints(x)\n"
    ));
    at(
        "fn f():\n    x = []\n    x = [1]\n    x.append(«True»)\n",
        &["M2008"],
    );
    accepts(&body("x = []\nx = []\nx.append(1)"));
    rejects("fn f():\n    «x» = []\n    x = []\n", "M2007", &["x"]);
}

#[test]
fn two_open_lists_can_be_joined() {
    accepts(&format!(
        "{HELPERS}fn f():\n    a = []\n    b = []\n    a = b\n    a.append(1)\n    ints(b)\n    ints(a)\n"
    ));
    at(
        "fn f():\n    a = []\n    b = []\n    a = b\n    a.append(1)\n    b.append(«True»)\n",
        &["M2008"],
    );
}

#[test]
fn a_write_to_an_element_is_checked_like_an_append() {
    // After the evidence it is an assignment to an element of that type.
    let found = report(
        "fn f():\n    x = []\n    x.append(1)\n    x[0] = \"a\"\n",
        1,
    );
    assert!(["M2008", "M2030"].contains(&found[0].code()));
    // Before it, it is evidence like an append.
    at(
        "fn f():\n    x = []\n    x[0] = \"a\"\n    x.append(«1»)\n",
        &["M2008"],
    );
    at(
        "fn f():\n    x = []\n    x[0] = 1\n    x.append(«True»)\n",
        &["M2008"],
    );
    accepts(&format!(
        "{HELPERS}fn f():\n    x = []\n    x[0] = 1\n    ints(x)\n"
    ));
}

#[test]
fn nested_open_lists_settle_together() {
    types(
        &body("«x» = []\nx.append([])\nx[0].append(1)\n«y» = x"),
        &["list[list[i64]]", "list[list[i64]]"],
    );
}

#[test]
fn a_direct_conversion_changes_the_type_from_there_on() {
    accepts(
        "fn g(a: f32):\n    pass\nfn h(a: list[int]):\n    pass\nfn f():\n    x = []\n    y = x[0]\n    y = f32(2)\n    g(y)\n    x.append(1)\n    h(x)\n",
    );
    // What was open before the conversion still settles.
    related(
        &format!(
            "{HELPERS}fn f():\n    x = []\n    y = x[0]\n    text(‹y›)\n    y = f32(2)\n    x.append(«1»)\n"
        ),
        "M2008",
    );
}

#[test]
fn an_assignment_and_evidence_on_two_paths_meet_at_the_join() {
    at(
        "fn f(flag: bool):\n    x = []\n    if flag:\n        x = [1]\n    else:\n        x.append(«True»)\n",
        &["M2008"],
    );
    accepts(&format!(
        "{HELPERS}fn f(flag: bool):\n    x = []\n    if flag:\n        x = [1]\n    else:\n        x.append(2)\n    ints(x)\n"
    ));
}
