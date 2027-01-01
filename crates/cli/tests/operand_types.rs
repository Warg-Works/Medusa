//! An operator reports operands that it does not take.
//! @spec FR-4, NFR-2
mod findings;
mod semantics;
mod support;
use findings::at;
use semantics::accepts;

const DECLARED: &str = "record R:\n    v: int\ntype UserID = u64\n";

/// Operand types that no arithmetic operator takes, beside str.
const KINDS: [&str; 7] = [
    "bool",
    "char",
    "list[int]",
    "R",
    "tuple[int, int]",
    "unit",
    "UserID",
];

#[test]
fn a_binary_operator_rejects_each_of_these_on_either_side() {
    for kind in KINDS {
        let mut source = format!("{DECLARED}fn f(x: int, y: {kind}):\n");
        let mut codes = Vec::new();
        for op in ["+", "-", "*"] {
            for (left, right) in [("x", "y"), ("y", "x"), ("y", "y")] {
                source.push_str(&format!("    _ = {left} «{op}» {right}\n"));
                codes.push("M2014");
            }
        }
        at(&source, &codes);
    }
}

#[test]
fn a_sign_rejects_them_too() {
    for kind in KINDS.into_iter().chain(["str"]) {
        at(
            &format!("{DECLARED}fn f(y: {kind}):\n    _ = «-»y\n    _ = «+»y\n"),
            &["M2014", "M2014"],
        );
    }
}

#[test]
fn only_the_sum_of_two_texts_is_a_text() {
    accepts("fn f(a: str, b: str) -> str = a + b\nfn g() -> str = \"a\" + \"b\" + \"c\"\n");
    at(
        "fn f(a: str, n: int):\n    _ = a «+» 1\n    _ = 1 «+» a\n    _ = a «-» \"b\"\n    _ = a «*» 2\n    _ = a «*» a\n    _ = a «+» n\n",
        &["M2014"; 6],
    );
}

#[test]
fn a_chain_a_constant_and_code_that_does_not_run_are_checked() {
    at("fn f(x: int):\n    _ = x + x «+» True + x\n", &["M2014"]);
    at("N = True «+» 1\n", &["M2014"]);
    at(
        "fn f(x: int):\n    if False:\n        _ = x «+» True\n",
        &["M2014"],
    );
    at("fn f(x: int):\n    return\n    _ = «-»True\n", &["M2014"]);
}

#[test]
fn a_compound_assignment_follows_its_operator() {
    for (declared, assignment, code) in [
        ("x = 5", "x «//=» 0", "M2015"),
        ("x = 5", "x «%=» 0", "M2015"),
        ("x = 5", "x «/=» 2", "M2014"),
        ("x = 5", "x «<<=» 65", "M2016"),
        ("x = 5", "x «**=» -1", "M2017"),
        ("x: u8 = 5", "x «<<=» 8", "M2016"),
        ("x = 5", "x «+=» True", "M2014"),
        ("x = True", "x «+=» True", "M2014"),
        ("x = \"a\"", "x «-=» \"b\"", "M2014"),
        ("x: f64 = 1.0", "x «//=» 2.0", "M2014"),
    ] {
        at(
            &format!("fn f():\n    {declared}\n    {assignment}\n"),
            &[code],
        );
    }
    accepts("fn f():\n    s = \"a\"\n    s += \"b\"\n    x = 5\n    x += u8(1)\n");
}

#[test]
fn a_direct_literal_takes_the_type_of_its_target() {
    for assignment in [
        "x &= 15", "x |= 15", "x ^= 255", "x <<= 7", "x >>= 7", "x //= 3", "x %= 3", "x **= 2",
    ] {
        accepts(&format!("fn f():\n    x: u8 = 1\n    {assignment}\n"));
    }
    accepts("fn f():\n    x: f32 = 1.0\n    x /= 2\n    x /= 0.5\n    x **= 2.0\n");
}

#[test]
fn the_result_still_has_to_fit_the_target() {
    at("fn f():\n    n: i8 = 1\n    «n» += i16(2)\n", &["M2030"]);
    // Proof for this round: a Boolean operand is no longer only a poor fit.
    at("fn f():\n    n: i8 = 1\n    n «+=» True\n", &["M2014"]);
}
