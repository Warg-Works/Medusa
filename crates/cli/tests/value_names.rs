//! M26.5.2: a value name is checked wherever it is declared.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function};
use findings::at;
use semantics::accepts;

/// One M2005 at the marked declaration, and none at its uses.
fn invalid(cases: &mut Cases, marked: &str) {
    cases.case(marked, || {
        at(marked, &["M2005"]);
    });
}

#[test]
fn wherever_a_value_name_is_declared() {
    let mut cases = Cases::default();
    for marked in [
        "fn f(«Bad»: int):\n    _ = Bad\n",
        "fn f(n: int):\n    for «Bad» in 0 to n:\n        _ = Bad\n",
        "record R:\n    «Bad»: int\nfn f(r: R) -> int = r.Bad\n",
        "component C:\n    «Bad»: int\n",
        "fn f():\n    g: fn(int) -> int = («Bad») => Bad\n",
        "fn f():\n    g = fn(«Bad»: int) -> int:\n        return Bad\n",
        "fn f():\n    _ = [Bad for «Bad» in [1]]\n",
        "fn f(n: int):\n    match n:\n        case «Bad»:\n            _ = Bad\n",
        "fn f(t: tuple[int, int]):\n    match t:\n        case («Bad», b):\n            _ = Bad\n",
        "fn f(n: int):\n    with n as «Bad»:\n        _ = Bad\n",
        "fn f():\n    «Bad», y = 1, 2\n    _ = Bad\n",
        "fn f():\n    («Bad», y) = (1, 2)\n    _ = Bad\n",
        "fn f():\n    for («a_B», b) in [(1, 2)]:\n        _ = a_B\n",
        "fn f(«_Bad»: int):\n    pass\n",
    ] {
        invalid(&mut cases, marked);
    }
    cases.finish();
}

#[test]
fn a_variable_a_constant_and_a_discard_name_pass() {
    let mut cases = Cases::default();
    for source in [
        "fn f(value: int, ROOM: int, __x: int, _: int):\n    _ = value + ROOM + __x\n",
        "fn f():\n    for i in 0 to 3:\n        _ = i\n    _, y = 1, 2\n    _ = y\n",
        "record R:\n    a_b: int\n    LIMIT: int\n",
        "fn f():\n    _ = [item for item in [1]]\n",
        "fn id[T, N](x: T) -> T = x\n",
    ] {
        cases.case(source, || {
            assert_eq!(answer(source).codes(), [""; 0], "{source}");
        });
    }
    cases.finish();
}

#[test]
fn another_error_beside_it_is_still_reported() {
    let source = "fn f(«Bad»: int):\n    «s»: str = 1\n";
    at(source, &["M2005", "M2030"]);
    accepts(&function("", "pass"));
}
