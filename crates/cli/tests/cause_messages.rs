//! M26.5.4: a message about a default or a constant names the cause.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function, help};
use findings::at;
use semantics::rejects;

#[test]
fn an_unknown_name_in_a_default_is_the_only_message() {
    at("fn f(x: int = «missing»):\n    pass\n", &["M2002"]);
    at("fn f(x: int = 1 + «missing»):\n    pass\n", &["M2002"]);
    at(
        "fn f(x: int = «missing», y: str = «1»):\n    pass\n",
        &["M2002", "M2023"],
    );
}

#[test]
fn an_update_of_a_constant_is_advised_with_the_new_value() {
    let mut cases = Cases::default();
    for (line, value) in [
        ("«LIMIT» += 1", "LIMIT + 1"),
        ("«LIMIT» *= 2", "LIMIT * 2"),
        ("«LIMIT» = 4", "4"),
    ] {
        let marked = format!("‹LIMIT› = 3\nfn f():\n    {line}\n");
        cases.case(line, || {
            let found = rejects(&marked, "M2001", &[]);
            assert_eq!(help(&found), [format!("Use a new variable for {value}.")]);
        });
    }
    cases.finish();
}

/// The help for an assignment of this value to a constant.
fn advice(value: &str) -> Vec<String> {
    let source = format!("XS = \"a\"\nfn f():\n    XS = {value}\n");
    let found = findings::report(&source, 1);
    assert_eq!(found[0].code(), "M2001");
    help(&found[0].value)
}

#[test]
fn a_long_value_or_one_over_several_lines_is_not_copied() {
    let mut cases = Cases::default();
    let short = format!("\"{}\"", "a".repeat(58));
    assert_eq!(short.chars().count(), 60);
    cases.case("60 characters are copied", || {
        assert_eq!(advice(&short), [format!("Use a new variable for {short}.")]);
    });
    let long = format!("\"{}\"", "a".repeat(59));
    for value in [long.as_str(), "[\n        1,\n        2,\n    ]"] {
        cases.case(value, || {
            let lines = advice(value);
            for line in &lines {
                assert!(!line.contains('\n'), "{line:?}");
                assert!(!line.contains("aaaa") && !line.contains("1,"), "{line:?}");
            }
        });
    }
    cases.finish();
}

#[test]
fn a_write_through_a_constant_stands_beside_a_wrong_argument() {
    let mut cases = Cases::default();
    for (argument, code) in [
        ("missing", "M2002"),
        ("1 // 0", "M2015"),
        ("u8(300)", "M2013"),
    ] {
        let source = function("", &format!("XS = [1]\nXS.append({argument})"));
        cases.case(argument, || {
            assert_eq!(answer(&source).codes(), ["M2001", code], "{source}");
        });
    }
    cases.finish();
}
