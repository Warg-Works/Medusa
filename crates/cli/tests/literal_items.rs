//! The items of a list, a set and a tuple have to agree.
//! @spec FR-3, NFR-2
mod findings;
mod occurrences;
mod semantics;
mod support;
use findings::{at, related};
use occurrences::types;
use semantics::{accepts, body, rejects};

#[test]
fn the_first_item_that_does_not_fit_is_reported_with_the_first_typed_one() {
    related("fn f():\n    a = [‹1›, «True»]\n", "M2008");
    related("fn f(x: int):\n    a = [‹x›, «\"hi\"»]\n", "M2008");
    related("fn f():\n    a = {‹1›, «True»}\n", "M2008");
    related("fn f():\n    a = [‹1›, 2, «True», False]\n", "M2008");
    let found = findings::report("fn f():\n    a = [[1], [True]]\n", 1);
    assert_eq!(found[0].code(), "M2008");
    assert!(["[True]", "True"].contains(&found[0].at.as_str()));
    // Only the missing name is at fault.
    at("fn f():\n    a = [1, «missing»]\n", &["M2002"]);
}

#[test]
fn a_place_that_asks_for_a_type_is_the_related_one() {
    related(
        "fn g(‹a›: list[int]):\n    pass\nfn f():\n    g([1, «True»])\n",
        "M2008",
    );
    related("fn f():\n    ‹a›: list[int] = [1, «True»]\n", "M2008");
    related(
        "fn f():\n    ‹a›: list[int] = []\n    a = [1, «True»]\n",
        "M2008",
    );
    for marked in [
        "fn f(a: list[int] = [1, «True»]):\n    pass\n",
        "fn f() -> list[int]:\n    return [1, «True»]\n",
        "fn f() -> list[int] = [1, «True»]\n",
        "fn f(flag: bool) -> list[int]:\n    return [2] if flag else [1, «True»]\n",
    ] {
        at(marked, &["M2008"]);
    }
}

#[test]
fn a_literal_takes_the_type_of_a_typed_item_beside_it() {
    types(
        &body("A: u8 = 1\n«b» = [A, 1]\n«c» = [1, A]"),
        &["list[u8]", "list[u8]"],
    );
    at("fn f(x: u8):\n    a = [x, «300»]\n", &["M2010"]);
    at("fn f(x: u8):\n    a = [«300», x]\n", &["M2010"]);
}

#[test]
fn an_empty_list_is_rejected_by_a_place_that_asks_for_something_else() {
    at(
        "fn g(a: int):\n    pass\nfn f():\n    g(«[]»)\n",
        &["M2025"],
    );
    at("fn f(a: int = «[]»):\n    pass\n", &["M2023"]);
    at("fn f() -> int:\n    return «[]»\n", &["M2026"]);
    let found = findings::report("fn f() -> int:\n    return 1 if False else []\n", 1);
    assert_eq!(found[0].code(), "M2026");
}

#[test]
fn an_empty_list_passes_where_nothing_asks_for_another_type() {
    accepts("fn f():\n    a = [[1], []]\n");
    accepts("fn f(c: bool):\n    a = [1] if c else []\n");
    accepts("fn f():\n    a = []\n    a = []\n    a.append(1)\n    a = [2]\n");
    related("fn f():\n    a = [‹1›, «[]»]\n", "M2008");
}

#[test]
fn a_comprehension_for_an_array_has_no_wrong_number_of_items() {
    // What else it gives is left open: the number of its items is not written.
    for marked in [
        "fn f():\n    a: array[int, 3] = [x for x in [7, 42, 9]]\n",
        "fn pick(values: array[int, 3]) -> int = values[0]\nfn f():\n    a = pick([x for x in [7, 42, 9]])\n",
        "fn f() -> array[int, 3] = [x for x in [7, 42, 9]]\n",
    ] {
        let source = report::Source::new(semantics::FILE, marked);
        let parsed = syntax::parse(&source);
        assert!(parsed.diagnostics.is_empty(), "invalid fixture: {marked}");
        let checked = check::check(&source, &parsed);
        assert!(
            checked.diagnostics.iter().all(|d| d.code != "M2008"),
            "{marked}"
        );
    }
}

#[test]
fn a_bracket_literal_takes_an_expected_array() {
    let pick = "fn pick(values: array[i32, 3]) -> i32 = values[0]\n";
    accepts(&format!("{pick}fn f():\n    a = pick([7, 42, 9])\n"));
    accepts("fn f() -> array[int, 2] = [1, 2]\n");
    accepts("fn f():\n    a: array[u8, 3] = [1, 2, 3]\n    b: array[u8, 3] = a\n");
    types(
        &body("«a»: array[i32, 3] = [1, 2, 3]\n«b» = a"),
        &["array[i32, 3]", "array[i32, 3]"],
    );
    for (items, count) in [("7, 42", "2"), ("1, 2, 3, 4", "4")] {
        rejects(
            &format!("{pick}fn f():\n    a = pick(«[{items}]»)\n"),
            "M2008",
            &["3", count],
        );
    }
    // Without an expected array it stays a list.
    types(
        &body("«a» = [1, 2, 3]\n«a».append(4)"),
        &["list[i64]", "list[i64]"],
    );
}

#[test]
fn the_built_in_program_of_the_thin_path_passes() {
    accepts(include_str!("../../plan/src/thin.dusa"));
}

#[test]
fn a_tuple_takes_the_type_of_each_item() {
    types(&body("«t» = (\"a\", 1)"), &["tuple[str, i64]"]);
    accepts("fn g(t: tuple[str, int]):\n    pass\nfn f():\n    g((\"a\", 1))\n");
    accepts("fn f(x: int) -> int = (x)\n");
    at(
        "fn g(t: tuple[int, str]):\n    pass\nfn f():\n    g((«\"a\"», «1»))\n",
        &["M2008", "M2008"],
    );
    at("fn f() -> tuple[int, str] = (1, «2»)\n", &["M2008"]);
}
