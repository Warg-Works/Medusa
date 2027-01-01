//! The functions of the prelude have signatures like any other function.
//! @spec FR-3, NFR-2
mod findings;
mod semantics;
mod support;
use findings::at;
use semantics::accepts;

/// A built-in name says what a function of the file with that name says, but
/// relates no declaration.
fn like_a_function(signature: &str, params: &str, call: &str, code: &str) {
    let built_in = format!("fn f({params}):\n    _ = {call}\n");
    let own = format!("{signature}\n    pass\n{built_in}");
    let built_in = at(&built_in, &[code]);
    let own = at(&own, &[code]);
    assert_eq!(built_in[0].value["message"], own[0].value["message"]);
    assert_eq!(built_in[0].related, Vec::<String>::new());
}

#[test]
fn the_words_are_those_of_a_function_of_the_file() {
    like_a_function("fn byte_len(text: str):", "", "byte_len(«1»)", "M2025");
    like_a_function("fn panic(message: str):", "", "panic(«1»)", "M2025");
    like_a_function("fn assert(condition: bool):", "", "assert(«1»)", "M2025");
    like_a_function("fn byte_len(text: str):", "", "«byte_len»()", "M2024");
    like_a_function("fn chars(text: str):", "s: str", "chars(s, «s»)", "M2024");
    like_a_function(
        "fn bytes_of(text: str):",
        "s: str",
        "bytes_of(«x»=s)",
        "M2024",
    );
}

#[test]
fn each_name_wants_its_number_of_arguments() {
    for call in [
        "«len»()",
        "len(xs, «xs»)",
        "len(«y»=xs)",
        "«byte_len»()",
        "«chars»()",
        "«graphemes»()",
        "«bytes_of»()",
        "«panic»()",
        "«assert»()",
        "«debug_assert»()",
        "«trunc_div»(1)",
        "«rem»(1)",
        "«ceil_div»(1)",
        "rem(1, 2, «3»)",
        "«is_close»(1.0)",
        "is_close(1.0, 2.0, «tol»=0.1)",
        "«drop»()",
        "drop(xs, «xs»)",
    ] {
        at(
            &format!("fn f(xs: list[int]):\n    _ = {call}\n"),
            &["M2024"],
        );
    }
}

#[test]
fn methods_and_arithmetic_policies_want_theirs() {
    for call in [
        "xs.append()",
        "xs.append(1, 2)",
        "xs.copy(1)",
        "xs.copy(True)",
        "wrapping.add(x)",
        "checked.sub(x)",
        "saturating.mul(x)",
        "wrapping.pow(x)",
        "checked.neg(x, x)",
    ] {
        let found = findings::report(&format!("fn f(xs: list[int], x: u8):\n    _ = {call}\n"), 1);
        assert_eq!(found[0].code(), "M2024", "{call}");
    }
    accepts(
        "fn f(xs: list[int], x: u8, y: i8):\n    xs.append(1)\n    _ = xs.copy()\n    _ = wrapping.add(x, 1)\n    _ = checked.sub(x, x)\n    _ = saturating.mul(x, x)\n    _ = wrapping.neg(y)\n    _ = checked.pow(x, 2)\n",
    );
}

#[test]
fn each_name_wants_its_kinds() {
    for call in [
        "len(«1»)",
        "len(«True»)",
        "byte_len(«1»)",
        "chars(«1»)",
        "graphemes(«True»)",
        "bytes_of(«1»)",
        "panic(«True»)",
        "assert(«1»)",
        "debug_assert(«\"a\"»)",
    ] {
        at(&format!("fn f():\n    _ = {call}\n"), &["M2025"]);
    }
    for (kind, call) in [
        ("list[int]", "byte_len(«x»)"),
        ("R", "len(«x»)"),
        ("f64", "len(«x»)"),
    ] {
        at(
            &format!("record R:\n    v: int\nfn f(x: {kind}):\n    _ = {call}\n"),
            &["M2025"],
        );
    }
    accepts(
        "fn f(s: str, a: list[int], b: slice[u8], c: array[int, 2], d: dict[str, int], e: set[int], g: buffer[int]):\n    _ = len(s)\n    _ = len(a)\n    _ = len(b)\n    _ = len(c)\n    _ = len(d)\n    _ = len(e)\n    _ = len(g)\n    _ = byte_len(s)\n    _ = chars(s)\n    _ = graphemes(s)\n    _ = bytes_of(s)\n    assert(len(a) > 0)\n    debug_assert(True)\n",
    );
}

#[test]
fn names_with_a_default_stay_optional() {
    accepts(
        "fn f(x: int, xs: list[int]):\n    print()\n    print(x, end=\"\")\n    print(x, x, sep=\",\", end=\"\")\n    _ = is_close(1.0, 2.0)\n    _ = is_close(1.0, 2.0, rel=0.1)\n    _ = is_close(1.0, 2.0, rel=0.1, abs=0.5)\n    _ = sum(xs, axis=0)\n    _ = trunc_div(x, 2)\n    _ = rem(x, 2)\n    _ = ceil_div(x, 2)\n    drop(x)\n",
    );
    at("fn f():\n    print(«endl»=\"\")\n", &["M2024"]);
}

#[test]
fn only_an_accepted_call_writes_or_ends_a_path() {
    // Neither a second message about the constant, nor about the path.
    let found = findings::report("fn f():\n    XS = [1]\n    XS.append()\n", 1);
    assert_eq!(found[0].code(), "M2024");
    at("fn «f»() -> int:\n    panic(«1»)\n", &["M2026", "M2025"]);
    at("fn «f»() -> int:\n    «panic»()\n", &["M2026", "M2024"]);
}

#[test]
fn a_function_of_the_file_wins_over_the_built_in_one() {
    accepts("fn len(a: int, b: int) -> int = a\nfn f() -> int = len(1, 2)\n");
    accepts("fn assert(n: int) -> int = n\nfn f() -> int = assert(1)\n");
    at("fn f():\n    assert(«1»)\n", &["M2025"]);
}
