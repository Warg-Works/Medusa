//! `(p)` in a pattern is a group and `(p,)` a tuple of one, as in an expression (Appendix A).
//! @spec FR-1

mod formatting;
mod support;

use formatting::formatted_inside;
use support::statement;

/// The outline of a pattern in `case`.
fn pattern(text: &str) -> String {
    let outline = statement(&format!("match a:\n    case {text}:\n        pass"));
    outline
        .strip_prefix("(Match match a (Suite : (Arm case ")
        .and_then(|rest| rest.strip_suffix(" (Suite : (Pass pass)))))"))
        .unwrap_or_else(|| panic!("{outline}"))
        .to_string()
}

#[test]
fn a_comma_tells_a_tuple_from_a_group() {
    for (text, expected) in [
        ("(a)", "(Paren ( a ))"),
        ("(a,)", "(Tuple ( a , ))"),
        ("(a, b)", "(Tuple ( a , b ))"),
        ("(a, b,)", "(Tuple ( a , b , ))"),
        ("((a))", "(Paren ( (Paren ( a )) ))"),
        ("((a),)", "(Tuple ( (Paren ( a )) , ))"),
        ("((a,))", "(Paren ( (Tuple ( a , )) ))"),
        ("(1 to 3)", "(Paren ( (Range 1 to 3) ))"),
        (
            "('a' | 'b') | c",
            "(Alternatives (Paren ( (Alternatives 'a' | 'b') )) | c)",
        ),
        // Only the elements of a tuple have names.
        ("(x=a)", "(Tuple ( (Argument x = a) ))"),
        // The parentheses of a variant are neither.
        (
            "P((a))",
            "(Destructure (Path P) (Arguments ( (Paren ( a )) )))",
        ),
    ] {
        assert_eq!(pattern(text), expected, "{text}");
    }
    assert_eq!(
        statement("for (i) in a:\n    pass"),
        "(For for (Paren ( i )) in a (Suite : (Pass pass)))"
    );
}

#[test]
fn a_broken_group_gets_no_comma() {
    // The example of the review of M2.
    assert_eq!(
        formatted_inside(
            "match a:\n    case (\"add\"  # the usual name\n        | \"plus\"):\n        pass"
        ),
        "match a:\n    case (\n        \"add\"  # the usual name\n        | \"plus\"\n    ):\n        pass\n"
    );
    let [a, b] = ["a", "b"].map(|name| name.repeat(50));
    assert_eq!(
        formatted_inside(&format!("match a:\n    case ({a} | {b}):\n        pass")),
        format!("match a:\n    case (\n        {a}\n        | {b}\n    ):\n        pass\n")
    );
    assert_eq!(
        formatted_inside("for (i  # each\n) in a:\n    pass"),
        "for (\n    i  # each\n) in a:\n    pass\n"
    );
}

#[test]
fn a_broken_tuple_keeps_its_commas() {
    assert_eq!(
        formatted_inside("match a:\n    case (b,  # one\n    ):\n        pass"),
        "match a:\n    case (\n        b,  # one\n    ):\n        pass\n"
    );
    assert_eq!(
        formatted_inside("match a:\n    case (b,  # one\n        c):\n        pass"),
        "match a:\n    case (\n        b,  # one\n        c,\n    ):\n        pass\n"
    );
    // Joined again, only the tuple of one keeps it.
    assert_eq!(
        formatted_inside(
            "match a:\n    case (\n        b,\n    ):\n        pass\n    case (\n        b,\n        c,\n    ):\n        pass"
        ),
        "match a:\n    case (b,):\n        pass\n    case (b, c):\n        pass\n"
    );
}
