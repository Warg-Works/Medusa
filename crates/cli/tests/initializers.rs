//! An initializer is checked against the declared type like any assignment.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::{at, related};
use semantics::accepts;

const HELPERS: &str = "fn g() -> int = 1\n";

/// A declaration with an initializer says what the same declaration followed by
/// an assignment says.
fn as_assigned(params: &str, before: &str, ty: &str, value: &str) {
    let together = format!("{HELPERS}fn f({params}):\n    {before}\n    «y»: {ty} = {value}\n");
    let apart = format!("{HELPERS}fn f({params}):\n    {before}\n    y: {ty}\n    «y» = {value}\n");
    let together = at(&together, &["M2030"]);
    let apart = at(&apart, &["M2030"]);
    assert_eq!(together[0].value["message"], apart[0].value["message"]);
    assert_eq!(together[0].value["cause"], apart[0].value["cause"]);
    assert_eq!(together[0].related.len(), apart[0].related.len());
}

#[test]
fn a_variable_rejects_a_value_of_another_type() {
    as_assigned("x: int", "pass", "str", "x");
    as_assigned("", "pass", "str", "g()");
    as_assigned("", "pass", "str", "[1, 2][0]");
    as_assigned("x: int, flag: bool", "pass", "str", "x if flag else x");
    as_assigned("t: tuple[int, int]", "pass", "str", "t");
    as_assigned("xs: list[int]", "pass", "int", "xs");
    as_assigned("", "pass", "str", "[1]");
    as_assigned("", "c = fn() -> int:\n        return 1", "str", "c()");
}

#[test]
fn a_constant_of_the_function_or_the_module_rejects_it_too() {
    for marked in [
        "«LIMIT»: bool = 123\n",
        "fn f():\n    «LIMIT»: u8 = True\n",
        "fn f(x: int):\n    «LIMIT»: str = x\n",
    ] {
        let found = at(marked, &["M2030"]);
        assert!(!found[0].related.is_empty(), "{marked}");
    }
}

#[test]
fn a_char_takes_a_text_of_one_scalar_only() {
    accepts("fn f():\n    a: char = \"a\"\n    b: char = 'b'\n");
    for value in ["\"ab\"", "\"\""] {
        let source = format!("fn f():\n    a: char = {value}\n");
        findings::report(&source, 1);
    }
}

#[test]
fn the_binding_keeps_its_declared_type_and_loses_the_value() {
    at(
        "fn g(a: u8):\n    pass\nfn f():\n    «LIMIT»: u8 = True\n    n = LIMIT + 1\n    g(n)\n",
        &["M2030"],
    );
    at(
        "fn f(x: int):\n    «LIMIT»: u8 = i64(300)\n    n = LIMIT + u8(255)\n",
        &["M2030"],
    );
    at(
        "fn g(a: str):\n    pass\nfn f(x: int):\n    «y»: str = x\n    g(y)\n",
        &["M2030"],
    );
}

#[test]
fn a_fitting_initializer_passes_and_a_wrong_one_relates_its_declaration() {
    accepts(
        "LIMIT: u8 = 200\nfn f(x: int) -> int:\n    y: int = x\n    z: list[int] = [x]\n    return y\n",
    );
    related("fn f(x: int):\n    ‹y›: str\n    «y» = x\n", "M2030");
    at("fn f(x: int):\n    «y»: str = x\n", &["M2030"]);
}
