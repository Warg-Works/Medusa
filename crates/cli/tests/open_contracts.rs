//! Every place that asks for a list settles an open one.
//! @spec FR-3, NFR-2
mod findings;
mod occurrences;
mod semantics;
mod support;
use findings::{at, related, report};
use occurrences::types;
use semantics::accepts;

const HELPERS: &str = "record Bag:\n    items: list[int]\nfn take(p: list[int]):\n    pass\nfn named(*, p: list[int]):\n    pass\nfn many(*p: list[int]):\n    pass\n";

/// A place that asks for a list[int] settles `x`, so text does not fit after it.
fn settles(params: &str, result: &str, place: &str) {
    let head = format!("{HELPERS}fn f({params}){result}:\n    x = []\n");
    accepts(&format!("{head}    {place}\n"));
    // After the place, and a return would leave nothing to run behind it.
    let mut place_lines = place.to_owned();
    if let Some(value) = place.strip_prefix("return ") {
        place_lines = format!("if flag:\n        return {value}");
    }
    let end = if place_lines.starts_with("if flag") {
        "\n    return [0]"
    } else {
        ""
    };
    at(
        &format!("{head}    {place_lines}\n    x.append(«\"a\"»){end}\n"),
        &["M2008"],
    );
}

#[test]
fn an_argument_is_evidence() {
    settles("", "", "take(x)");
    settles("", "", "named(p=x)");
    settles("", "", "many(x)");
    settles("h: fn(list[int]) -> unit", "", "h(x)");
    related(
        "fn take(p: list[int]):\n    pass\nfn f():\n    x = []\n    take(‹x›)\n    x.append(«\"a\"»)\n",
        "M2008",
    );
}

#[test]
fn a_result_and_a_declaration_are_evidence() {
    settles("flag: bool", " -> list[int]", "return x");
    settles("", "", "y: list[int] = x");
    settles("", "", "YS: list[int] = x");
    accepts("fn f() -> list[int]:\n    x = []\n    return x\n");
    accepts("fn f() -> list[int]:\n    return []\n");
    at(
        "fn f() -> list[int]:\n    x = []\n    x.append(\"a\")\n    return «x»\n",
        &["M2026"],
    );
}

#[test]
fn an_assignment_an_arm_and_an_item_are_evidence() {
    settles("b: Bag", "", "b.items = x");
    settles("xss: list[list[int]]", "", "xss[0] = x");
    settles("flag: bool, ys: list[int]", "", "y = x if flag else ys");
    settles("flag: bool, ys: list[int]", "", "y = ys if flag else x");
    settles("ys: list[int]", "", "y = [ys, x]");
}

#[test]
fn an_open_element_gets_its_type_from_a_place_that_takes_one() {
    let head = format!("{HELPERS}fn one(a: int):\n    pass\nfn f():\n    x = []\n");
    related(
        &format!("{head}    one(‹x[0]›)\n    x.append(«False»)\n"),
        "M2008",
    );
    accepts(&format!("{head}    one(x[0])\n    x.append(1)\n"));
    types(
        "fn one(a: int):\n    pass\nfn f():\n    «x» = []\n    one(x[0])\n",
        &["list[i64]"],
    );
}

#[test]
fn the_first_evidence_decides() {
    let head = format!("{HELPERS}fn f(ts: list[str]):\n    x = []\n");
    at(
        &format!("{head}    x.append(\"a\")\n    take(«x»)\n"),
        &["M2025"],
    );
    let found = report(&format!("{head}    take(x)\n    y: list[str] = x\n"), 1);
    assert_eq!(found[0].code(), "M2030");
    at(
        "fn one(a: list[str]):\n    pass\nfn two(a: list[int]):\n    pass\nfn f():\n    x = []\n    one(x)\n    two(«x»)\n",
        &["M2025"],
    );
}

#[test]
fn a_place_that_asks_for_no_list_gives_its_own_message_only() {
    at(
        "fn one(a: int):\n    pass\nfn f():\n    x = []\n    one(«x»)\n",
        &["M2025"],
    );
    at("fn f():\n    x = []\n    «y»: int = x\n", &["M2030"]);
    at("fn f() -> int:\n    x = []\n    return «x»\n", &["M2026"]);
}
