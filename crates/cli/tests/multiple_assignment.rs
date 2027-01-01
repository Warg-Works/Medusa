//! Several targets take their values at once, or one value apart.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::at;
use semantics::{accepts, rejects};

const PAIRS: &str = "fn ints(a: int, b: int):\n    pass\nfn mixed(a: int, b: str):\n    pass\nfn bytes(a: u8, b: u8):\n    pass\n";

fn accepted(rest: &str) {
    accepts(&format!("{PAIRS}{rest}"));
}

#[test]
fn values_are_evaluated_first_and_then_assigned_from_left_to_right() {
    accepted("fn f():\n    a, b = 1, 2\n    ints(a, b)\n");
    accepted("fn f():\n    a = 1\n    b = 2\n    a, b = b, a\n    ints(a, b)\n");
    accepted(
        "fn g(x: f32, y: int):\n    pass\nfn f():\n    x = 1\n    x, y = f32(x), x\n    g(x, y)\n",
    );
    at(
        "fn f():\n    a = 1\n    b = \"x\"\n    «a», «b» = b, a\n",
        &["M2030", "M2030"],
    );
    at(
        "fn f():\n    a = 1\n    b = 2\n    «a», «b» = True, False\n",
        &["M2030", "M2030"],
    );
}

#[test]
fn each_value_counts_like_an_assignment_of_its_own() {
    accepted("fn f():\n    _, a = 1, 2\n    b: int = a\n");
    accepted("fn f():\n    a: u8 = 1\n    b: u8 = 2\n    a, b = 200, 1\n    bytes(a, b)\n");
    accepted("fn f():\n    xs = [1, 2]\n    xs[0], xs[1] = xs[1], xs[0]\n");
    accepted(
        "fn g(x: list[int]):\n    pass\nfn f():\n    a, b = [], 1\n    a.append(2)\n    g(a)\n",
    );
    accepted(
        "fn g(x: f32, y: f32):\n    pass\nfn f():\n    x = 1\n    y = 2\n    x, y = f32(x), f32(y)\n    g(x, y)\n",
    );
    at(
        "fn f():\n    LIMIT = 1\n    a = 0\n    «LIMIT», a = 2, 3\n",
        &["M2001"],
    );
    at(
        "fn f():\n    a: u8 = 1\n    b: f32 = 0.0\n    a, b = «300», 1.0\n",
        &["M2010"],
    );
    at(
        "fn f():\n    xs = [1, 2]\n    n = 0\n    «xs[0]», n = True, 1\n",
        &["M2030"],
    );
    // Parentheses make it no direct conversion.
    at(
        "fn f():\n    a = 1\n    b = 0\n    «a», b = (f32(a), 2)\n",
        &["M2030"],
    );
}

#[test]
fn one_value_is_taken_apart() {
    accepted("fn f(t: tuple[int, str]):\n    a, b = t\n    mixed(a, b)\n");
    accepted(
        "fn g(a: int, b: str, c: bool):\n    pass\nfn f(t: tuple[int, tuple[str, bool]]):\n    a, (b, c) = t\n    g(a, b, c)\n",
    );
    accepted(
        "fn g(a: int, b: str, c: bool):\n    pass\nfn f(t: tuple[int, tuple[str, bool]]):\n    (a, (b, c)) = t\n    g(a, b, c)\n",
    );
    for source in ["list[u8]", "slice[u8]", "array[u8, 2]"] {
        accepted(&format!(
            "fn f(xs: {source}):\n    a, b = xs\n    bytes(a, b)\n"
        ));
    }
    rejects(
        "fn g(‹a›: str):\n    pass\nfn f(t: tuple[int, str]):\n    a, b = t\n    g(«a»)\n",
        "M2025",
        &["str"],
    );
    for source in ["int", "str", "bool"] {
        at(
            &format!("fn f(x: {source}):\n    a, b = «x»\n    print(a, b)\n"),
            &["M2034"],
        );
    }
}

#[test]
fn a_record_pattern_binds_its_names() {
    let point = "record P:\n    x: int\n    y: int\n";
    accepts(&format!(
        "{point}fn f(p: P):\n    P(x, y) = p\n    print(x, y)\n"
    ));
    accepts(&format!(
        "{point}fn f(p: P):\n    P(x=left, y=top) = p\n    print(left, top)\n"
    ));
}

#[test]
fn another_number_of_values_is_reported_at_what_has_no_partner() {
    for marked in [
        "fn f():\n    a, b = 1, 2, «3»\n    print(a, b)\n",
        "fn f():\n    a, b, «c» = 1, 2\n    print(a, b, c)\n",
    ] {
        at(marked, &["M2034"]);
    }
    rejects("fn f():\n    ‹a›, «a» = 1, 2\n", "M2003", &["a"]);
}

#[test]
fn loops_and_comprehensions_take_values_apart_too() {
    accepted(
        "fn f(pairs: list[tuple[int, str]]):\n    for (a, b) in pairs:\n        mixed(a, b)\n",
    );
    accepted(
        "fn g(a: int, b: str) -> int = a\nfn f(pairs: list[tuple[int, str]]):\n    x = [g(a, b) for (a, b) in pairs]\n    y: list[int] = x\n",
    );
    accepted("fn f(pairs: list[list[u8]]):\n    for (a, b) in pairs:\n        bytes(a, b)\n");
    at(
        "fn g(n: str):\n    pass\nfn f(pairs: list[tuple[int, str]]):\n    for (a, b) in pairs:\n        g(«a»)\n",
        &["M2025"],
    );
    at(
        "fn g(n: str) -> int = 0\nfn f(pairs: list[tuple[int, str]]):\n    x = [g(«a») for (a, b) in pairs]\n",
        &["M2025"],
    );
    let found = findings::report(
        "fn f(xs: list[int]):\n    for (a, b) in xs:\n        print(a, b)\n",
        1,
    );
    assert_eq!(found[0].code(), "M2034");
}
