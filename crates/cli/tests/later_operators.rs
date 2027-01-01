//! Operators on types of later modules are left to those modules, not rejected.
//! @spec FR-3, FR-4, NFR-2
mod findings;
mod places;
mod semantics;
mod support;
use findings::at;
use places::{later, waits_for};

/// A function with these parameters and this one line, after the declarations.
fn program(declarations: &str, parameters: &str, line: &str) -> String {
    let mut source = format!("{declarations}fn f{parameters}:\n");
    for part in line.lines() {
        source.push_str(&format!("    {part}\n"));
    }
    source
}

/// Each expression gets no message and is left to `module`.
fn values(declarations: &str, parameters: &str, expressions: &[&str], module: &str) {
    for expression in expressions {
        let line = format!("_ = «{expression}»");
        later(&program(declarations, parameters, &line), module);
    }
}

/// Each line gets no message, and something in it is left to `module`.
fn lines(declarations: &str, parameters: &str, lines: &[&str], module: &str) {
    for line in lines {
        waits_for(&program(declarations, parameters, line), &[module]);
    }
}

/// Each marked line stays rejected with this code.
fn refused(declarations: &str, parameters: &str, code: &str, lines: &[&str]) {
    for line in lines {
        at(&program(declarations, parameters, line), &[code]);
    }
}

#[test]
fn type_parameters_wait_for_generics() {
    let parameters = "[T: Numeric](a: T, b: T)";
    values(
        "",
        parameters,
        &[
            "a + b", "a - 1", "a * b", "-a", "+a", "~a", "a & b", "a << 1",
        ],
        "M7",
    );
    lines(
        "",
        parameters,
        &[
            "_ = a > 0",
            "_ = a == 1",
            "x = a\nx += b",
            "_ = not a",
            "_ = a and True",
            "_ = a or b",
            "if a:\n    pass",
            "while a:\n    break",
        ],
        "M7",
    );
    later(
        "fn f[T: Numeric](a: T, b: T) -> T:\n    return «a + b»\n",
        "M7",
    );
    refused("", "()", "M2014", &["_ = 1 «+» \"a\""]);
}

#[test]
fn records_take_only_the_operators_that_the_file_declares() {
    let record = "record P:\n    x: int\n";
    let plus = "@operator(\"+\")\nfn add(a: P, b: P) -> P = a\nrecord P:\n    x: int\n";
    let less = "@operator(\"<\")\nfn less(a: P, b: P) -> bool = True\nrecord P:\n    x: int\n";
    let minus = "@operator(\"-\")\nfn sub(a: P, b: P) -> P = a\nrecord P:\n    x: int\n";
    let parameters = "(p: P, q: P)";
    values(plus, parameters, &["p + q"], "M10");
    lines(plus, parameters, &["x = p\nx += q"], "M10");
    lines(less, parameters, &["_ = p < q"], "M10");
    refused(record, parameters, "M2014", &["_ = p «+» q", "_ = p «<» q"]);
    refused(minus, parameters, "M2014", &["_ = p «+» q"]);
}

#[test]
fn a_distinct_type_takes_only_the_operators_that_the_file_declares() {
    let plain = "type Id = u64\n";
    let plus = "@operator(\"+\")\nfn add(a: Id, b: Id) -> Id = a\ntype Id = u64\n";
    values(plus, "(a: Id, b: Id)", &["a + b"], "M10");
    refused(plain, "(a: Id, b: Id)", "M2014", &["_ = a «+» b"]);
}

#[test]
fn an_option_counts_as_its_inner_type() {
    values("", "(o: int?)", &["o + 1", "-o", "o * o"], "M6");
    lines("", "(o: int?)", &["_ = o > 0", "x = o\nx += 1"], "M6");
    lines(
        "",
        "(o: bool?)",
        &["_ = not o", "_ = o and True", "if o:\n    pass"],
        "M6",
    );
    refused("", "(o: list[int]?)", "M2014", &["_ = o «+» 1"]);
    refused("", "(o: int?)", "M2014", &["_ = «not» o"]);
    refused("", "(o: int?)", "M2032", &["if «o»:\n    pass"]);
}

#[test]
fn a_union_waits_for_aggregates() {
    values("", "(u: int | str)", &["u + 1", "-u", "u * 2"], "M6");
    lines(
        "",
        "(u: int | str)",
        &["_ = u == 1", "_ = u < 1", "x = u\nx += 1"],
        "M6",
    );
    refused("", "()", "M2014", &["_ = 1 «-» \"a\""]);
}

#[test]
fn a_refinement_is_read_as_its_base() {
    let small = "type Small: int:\n    where 0 <= value < 10\n";
    let name = "type Name: str:\n    where len(value) >= 3\n";
    values(
        small,
        "(s: Small)",
        &["s + 1", "100 - s", "-s", "s * s"],
        "M6",
    );
    lines(small, "(s: Small)", &["_ = s > 3", "x = s\nx += 1"], "M6");
    refused(name, "(s: Name)", "M2014", &["_ = s «-» 1", "_ = «-»s"]);
    refused(name, "(s: Name)", "M2032", &["if «s»:\n    pass"]);
}

#[test]
fn tensors_vectors_and_matrices_wait_for_their_module() {
    values(
        "",
        "(t: tensor[f32, (4,)])",
        &["t + t", "t * t", "t - 1.0", "-t", "t @ t"],
        "M12",
    );
    values("", "(t: tensor[int, (4,)])", &["t & t", "~t"], "M12");
    lines(
        "",
        "(t: tensor[f32, (4,)])",
        &["_ = t > 0.0", "x = t\nx += 1.0", "x = t\nx @= t"],
        "M12",
    );
    values("", "(v: vec[f32, 4])", &["v * 2.0", "v + v", "-v"], "M12");
    values(
        "",
        "(a: matrix[f32, 2, 2], v: vec[f32, 2])",
        &["a @ v", "a @ a"],
        "M12",
    );
    let bools = "(t: tensor[bool, (4,)])";
    refused("", bools, "M2032", &["if «t»:\n    pass"]);
    refused("", bools, "M2014", &["_ = t «and» True", "_ = «not» t"]);
}

#[test]
fn matrix_multiplication_needs_such_a_type() {
    let parameters = "(a: list[int], b: list[int], s: str)";
    refused(
        "",
        parameters,
        "M2014",
        &["_ = a «@» b", "_ = 1 «@» 2", "_ = s «@» s", "a «@=» b"],
    );
    lines("", "(t: tensor[f32, (4,)])", &["_ = t @ t"], "M12");
}

#[test]
fn pointers_handles_locks_and_trait_objects_wait() {
    values("", "(p: ptr[int])", &["p + 1"], "M7");
    values("", "(s: shared[int])", &["s + 1", "-s"], "M11");
    values("", "(w: weak[int])", &["w + 1"], "M11");
    lines("", "(c: cell[int])", &["c += 1"], "M11");
    lines("", "(a: atomic[int])", &["a += 1"], "M14");
    values("", "(m: mutex[int])", &["m + 1"], "M14");
    values(
        "trait T:\n    fn go()\n",
        "(t: dyn T)",
        &["-t", "t + 1"],
        "M10",
    );
    refused("", "(a: list[int])", "M2014", &["_ = «-»a"]);
}

#[test]
fn imported_types_wait_for_packages() {
    let import = "from lib import C\n";
    values(import, "(c: C, d: C)", &["c + d", "c * 2", "-c"], "M9");
    lines(
        import,
        "(c: C)",
        &["_ = c > 1", "x = c\nx += 1", "if c:\n    pass"],
        "M9",
    );
}

#[test]
fn a_type_that_nothing_declares_is_reported_once() {
    for line in [
        "_ = x + 1",
        "_ = -x",
        "x += 1",
        "_ = x @ x",
        "if x:\n    pass",
    ] {
        at(&program("", "(x: «Missing»)", line), &["M2002"]);
    }
}

#[test]
fn the_examples_of_the_specification_pass() {
    waits_for(
        "fn f[T: Numeric](a: T, b: T) -> T:\n    return a + b\n",
        &["M7"],
    );
    waits_for(
        "record Parameters:\n    slope: f64 = 0.0\n    bias: f64 = 0.0\n\nfn predict[N](p: Parameters, x: tensor[f64, (N,)]) -> tensor[f64, (N,)]:\n    return p.slope * x + p.bias\n",
        &["M12"],
    );
    waits_for(
        "fn energy[N](samples: tensor[f32, (N,)]) -> f32:\n    return sum(samples * samples)\n",
        &["M12"],
    );
    waits_for(
        "type Percent: int:\n    where 0 <= value <= 100\n\nfn remaining(p: Percent) -> Percent = Percent(100 - p)\n\nfn check_remaining(p: Percent):\n    assert(p + remaining(p) == 100)\n",
        &["M6"],
    );
}
