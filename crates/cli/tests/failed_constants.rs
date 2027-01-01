//! M26.2.4: a constant with a written type keeps it at its uses when its value fails.
//! @spec FR-3, FR-4, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function};
use findings::at;
use semantics::accepts;

const HEAD: &str = "fn g(a: str):\n    pass\n";

/// The uses of the constant, as `N` or as a local `x` of the same type, with the code
/// that the local form gives.
const USES: [(&str, &str); 7] = [
    ("s: str = @", "M2030"),
    ("g(@)", "M2025"),
    ("_ = @.nope", "M2009"),
    ("_ = @[0]", "M2018"),
    ("if @:\n    pass", "M2032"),
    ("_ = @()", "M2021"),
    ("M: u8 = @ + 300", "M2010"),
];

/// A constant with this value, and the same value for a local, each with every use.
fn like_a_local(cases: &mut Cases, ty: &str, value: &str, first: &str, uses: &[(&str, &str)]) {
    for (use_of, code) in uses {
        let line = use_of.replace('@', "x");
        let local = format!(
            "{HEAD}{}",
            function("", &format!("x: {ty} = {value}\n{line}"))
        );
        cases.case(format!("local {value}: {line}"), || {
            assert_eq!(answer(&local).codes(), [first, *code], "{local}");
        });
        let line = use_of.replace('@', "N");
        let constant = format!("{HEAD}N: {ty} = {value}\n{}", function("", &line));
        cases.case(format!("constant {value}: {line}"), || {
            assert_eq!(answer(&constant).codes(), [first, *code], "{constant}");
        });
    }
}

#[test]
fn a_literal_that_does_not_fit_keeps_the_type() {
    let mut cases = Cases::default();
    like_a_local(&mut cases, "u8", "300", "M2010", &USES);
    let marked = "fn g(a: str):\n    pass\nN: u8 = «300»\nfn f():\n    «s»: str = N\n    g(«N»)\n";
    cases.case(marked, || {
        at(marked, &["M2010", "M2030", "M2025"]);
    });
    let marked = "N: u8 = «300»\nfn f(a: str = «N»):\n    pass\n";
    cases.case(marked, || {
        at(marked, &["M2010", "M2023"]);
    });
    cases.finish();
}

#[test]
fn a_missing_name_and_a_division_by_zero_keep_the_type_too() {
    let mut cases = Cases::default();
    // An `int` does not go into a `u8`, whatever is added to it.
    let mut uses = USES;
    uses[6].1 = "M2030";
    like_a_local(&mut cases, "int", "missing", "M2002", &uses);
    like_a_local(&mut cases, "int", "1 // 0", "M2015", &uses);
    cases.finish();
}

#[test]
fn a_list_with_a_wrong_item_keeps_its_type() {
    let mut cases = Cases::default();
    let local = function("", "x: list[int] = [1, \"a\"]\nx.append(1)\ns: str = x");
    cases.case(&local, || {
        assert_eq!(answer(&local).codes(), ["M2008", "M2030"]);
    });
    let constant = function("", "N: list[int] = [1, \"a\"]\nN.append(1)\ns: str = N");
    cases.case(&constant, || {
        assert_eq!(answer(&constant).codes(), ["M2008", "M2001", "M2030"]);
    });
    cases.finish();
}

#[test]
fn nothing_that_depends_on_the_unknown_value_is_an_overflow_or_excluded() {
    let mut cases = Cases::default();
    let head = "N: u8 = 300\n";
    for line in [
        "_ = N + u8(255)",
        "_ = N * N",
        "_ = u8(1) // N",
        "_ = u8(1) // (N - N)",
        "_ = u8(1) << N",
    ] {
        let source = format!("{head}{}", function("", line));
        cases.case(line, || assert_eq!(answer(&source).codes(), ["M2010"]));
    }
    // Both arms of a condition on it can run.
    for lines in [
        "if N == 44:\n    _ = u8(255) + u8(1)",
        "if N != 44:\n    _ = u8(255) + u8(1)",
        "if N == 300:\n    pass\nelse:\n    _ = u8(255) + u8(1)",
    ] {
        let source = format!("{head}{}", function("", lines));
        cases.case(lines, || {
            assert_eq!(answer(&source).codes(), ["M2010", "M2012"]);
        });
    }
    cases.finish();
}

#[test]
fn a_constant_without_a_written_type_still_gives_no_second_message() {
    let mut cases = Cases::default();
    for (value, code) in [("missing", "M2002"), ("1 // 0", "M2015")] {
        for (use_of, _) in USES {
            let line = use_of.replace('@', "N");
            let source = format!("{HEAD}N = {value}\n{}", function("", &line));
            cases.case(format!("{value}: {line}"), || {
                assert_eq!(answer(&source).codes(), [code], "{source}");
            });
        }
    }
    accepts("N: u8 = 200\nfn f():\n    x: u8 = N\n");
    cases.finish();
}
