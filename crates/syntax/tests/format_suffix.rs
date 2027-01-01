//! A carriage return without a line feed is refused everywhere, also in a format specifier (1.1).
//! @spec FR-1, NFR-2

mod support;

use support::{expression, message, problems};

#[test]
fn a_carriage_return_in_a_specifier_is_refused() {
    for (text, expected) in [
        ("X = $\"{value:\r>5}\"\n", "M1003 1:14-1:15"),
        ("X = $\"{value:>5\r}\"\n", "M1003 1:16-1:17"),
        ("X = $\"{value:\r}\"\n", "M1003 1:14-1:15"),
        ("X = $'{value:\r}'\n", "M1003 1:14-1:15"),
        ("X = $\"\"\"{v:\r>5}\"\"\"\n", "M1003 1:12-1:13"),
        ("X = $\"{$\"{a:\r}\"}\"\n", "M1003 1:13-1:14"),
    ] {
        assert_eq!(problems(text), [expected], "{text:?}");
        assert!(message(text).contains("U+000D"), "{}", message(text));
    }
}

#[test]
fn each_of_them_is_named() {
    assert_eq!(
        problems("X = $\"{a:\r}{b:\r}\"\n"),
        ["M1003 1:10-1:11", "M1003 1:15-1:16"]
    );
}

#[test]
fn other_specifiers_stay_as_they_are() {
    for specifier in [":>5", ": >5", ":.2f", ":é^10", "::>4", ":08.3f"] {
        assert_eq!(
            expression(&format!("$\"{{value{specifier}}}\"")),
            format!("(Interpolated $\" (Placeholder {{ value {specifier} }}) \")")
        );
    }
}
