//! Each binary operator has one space on each side, also `@`, and an operator of two words stays
//! together (1.N3).
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};

#[test]
fn matrix_multiplication_has_a_space_on_both_sides() {
    for text in [
        "x = left@right",
        "x = left @ right",
        "x = left  @right",
        "x = left@  right",
    ] {
        assert_eq!(formatted_inside(text), "x = left @ right\n", "{text}");
    }
    assert_eq!(
        formatted_inside("x = f(a, b@c)@d@e[0]"),
        "x = f(a, b @ c) @ d @ e[0]\n"
    );
    assert_eq!(formatted_inside("x@=y"), "x @= y\n");
}

#[test]
fn a_long_element_breaks_before_it_and_keeps_the_space() {
    let [a, b] = ["a".repeat(60), "b".repeat(60)];
    assert_eq!(
        formatted(&format!("X = ({a}@{b})\n")),
        format!("X = (\n    {a}\n    @ {b}\n)\n")
    );
}

#[test]
fn an_attribute_has_no_space_behind_its_sign() {
    for text in [
        "@test\nfn f():\n    pass\n",
        "@test(1)\nfn f():\n    pass\n",
        "record R:\n    @a\n    b: int\n",
        "@test\nfn f():\n    x = a @ b\n",
    ] {
        assert_eq!(formatted(text), text);
    }
    assert_eq!(
        formatted("@ test\nfn f():\n    pass\n"),
        "@test\nfn f():\n    pass\n"
    );
}

#[test]
fn two_words_stay_together() {
    let [a, b] = ["a".repeat(60), "b".repeat(60)];
    for operator in ["is not", "not in"] {
        let [first, second] =
            <[&str; 2]>::try_from(operator.split(' ').collect::<Vec<_>>()).unwrap();
        let expected = format!("X = (\n    {a}\n    {operator} {b}\n)\n");
        for gap in [" ", "   ", "\n"] {
            let text = format!("X = ({a} {first}{gap}{second} {b})\n");
            assert_eq!(formatted(&text), expected, "{text}");
        }
        assert_eq!(
            formatted_inside(&format!("x = c  {first}   {second}  d")),
            format!("x = c {operator} d\n")
        );
        // Among other elements the next line is one step deeper.
        assert_eq!(
            formatted(&format!("X = f(c, {a} {operator} {b})\n")),
            format!("X = f(\n    c,\n    {a}\n        {operator} {b},\n)\n")
        );
    }
}
