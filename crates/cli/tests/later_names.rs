//! Names that later forms bind are known, and a later module types them.
//! @spec FR-3, FR-54, NFR-2
mod findings;
mod places;
mod semantics;
mod support;
use findings::at;
use places::{later, waits_for};
use semantics::accepts;

#[test]
fn self_is_known_in_a_method_of_a_component() {
    later(
        "component C:\n    n: int\n    fn me() -> int = «self».n\n",
        "M6",
    );
    later(
        "component C:\n    n: int\n    fn same(other: Self) -> Self:\n        return «self»\n",
        "M6",
    );
    accepts(
        "component C:\n    n: int\n    fn add(m: int) -> int:\n        total: int = self.n + m\n        return total\n",
    );
}

#[test]
fn self_is_known_in_a_method_of_a_trait() {
    later(
        "trait T:\n    fn go() -> int\n    fn twice() -> int:\n        return «self».go()\n",
        "M10",
    );
    accepts("trait T:\n    fn same(other: Self) -> bool\n");
    later(
        "trait T:\n    fn me() -> Self:\n        return «self»\n",
        "M10",
    );
}

#[test]
fn a_method_of_a_record_gets_no_second_message() {
    later(
        "record P:\n    n: int\n    fn size() -> int = «self».n\n",
        "M6",
    );
    later(
        "record P:\n    n: int\n    fn same() -> Self:\n        return «self»\n",
        "M6",
    );
}

#[test]
fn self_is_known_in_a_closure_of_a_method() {
    later(
        "component C:\n    n: int\n    fn me() -> int:\n        g = fn() -> int:\n            return «self».n\n        return g()\n",
        "M6",
    );
}

#[test]
fn outside_a_method_self_is_unknown() {
    for source in [
        "fn f():\n    _ = «self»\n",
        "fn f(x: «Self»):\n    pass\n",
        "component C:\n    n: int\n    static fn g() -> int = «self».n\n",
        "record P:\n    n: int\n    static fn g() -> int = «self».n\n",
    ] {
        at(source, &["M2002"]);
    }
    later(
        "component C:\n    n: int\n    fn me() -> int = «self».n\n",
        "M6",
    );
}

#[test]
fn with_binds_its_name_until_its_block_ends() {
    later(
        "fn f(p: str):\n    with p as d:\n        print(«d»)\n",
        "M6",
    );
    later(
        "fn f(p: str):\n    with p as d:\n        d.close()\n        n: int = «d»\n",
        "M6",
    );
    let found = at(
        "fn f(p: str):\n    with p as d:\n        pass\n    print(«d»)\n",
        &["M2002"],
    );
    assert!(found[0].words().contains('d'));
}

#[test]
fn an_import_binds_the_first_name_of_its_path() {
    later("import std.math\nfn f():\n    _ = «math.pi»\n", "M9");
    later(
        "import std.math\nfn f():\n    s: str = «math.sin(1.0)»\n",
        "M9",
    );
    at("import std.math\nfn f():\n    _ = «std»\n", &["M2002"]);
}

#[test]
fn an_import_with_another_name_binds_only_that_name() {
    later(
        "import std.math as m\nfn f():\n    _ = «m.sin(1.0)»\n",
        "M9",
    );
    at(
        "import std.math as m\nfn f():\n    _ = «math»\n",
        &["M2002"],
    );
}

#[test]
fn imported_names_and_their_members_wait_for_packages() {
    later(
        "from std.math import sin\nfn f():\n    s: str = «sin(1.0)»\n",
        "M9",
    );
    waits_for(
        "from net import Conn, limit\nfn f(c: Conn):\n    c.go()\n    _ = c.size\n    _ = limit.low\n",
        &["M9"],
    );
    waits_for("import server\nfn f():\n    server.nowhere()\n", &["M9"]);
}

#[test]
fn an_undeclared_type_is_reported_once() {
    for source in [
        "fn f(x: «Missing»):\n    y = x + 1\n    x.go()\n    n: int = x\n    for a in x:\n        print(a)\nfn g():\n    f(1)\n    f(\"a\")\n",
        "fn f(x: «Missing»):\n    if x:\n        _ = -x\n    _ = x[0]\n    a, b = x\n",
        "fn h() -> «Missing» = 1\nfn f():\n    s: str = h()\n    _ = s\n",
        "fn f(xs: list[«Missing»]):\n    for x in xs:\n        n: int = x + 1\n",
    ] {
        at(source, &["M2002"]);
    }
}
