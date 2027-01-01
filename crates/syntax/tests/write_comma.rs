//! In the brackets after a name, `write(...)` with one unnamed argument keeps its comma or its
//! lack of one, since the parentheses can hold a type (1.N3, Appendix A).
//! @spec FR-1

mod formatting;
mod support;

use formatting::formatted;

#[test]
fn a_comment_breaks_it_without_adding_a_comma() {
    // With a comma the parentheses hold a value, which `dyn T` is not (Appendix A).
    for (before, after, inner, commas) in [
        ("alias A = G[", "]", "dyn T", &[""][..]),
        ("alias A = G[", "]", "T", &["", ","]),
        ("X = a[", "]", "b", &["", ","]),
    ] {
        for comma in commas {
            assert_eq!(
                formatted(&format!("{before}write({inner}{comma}  # c\n){after}\n")),
                format!("{before}\n    write(\n        {inner}{comma}  # c\n    ),\n{after}\n")
            );
        }
    }
}

#[test]
fn joined_it_stays_as_it_was() {
    for text in [
        "X = a[write(b,)]\n",
        "X = a[write(b)]\n",
        "alias A = G[write(T,)]\n",
        "alias A = G[write(T)]\n",
        "X = a[0, write(b,)]\n",
    ] {
        assert_eq!(formatted(text), text);
    }
    assert_eq!(formatted("X = a[write( b , )]\n"), "X = a[write(b,)]\n");
}

#[test]
fn broken_by_its_length_it_stays_as_it_was() {
    let b = "b".repeat(90);
    for comma in ["", ","] {
        assert_eq!(
            formatted(&format!("X = a[write({b}{comma})]\n")),
            format!("X = a[\n    write(\n        {b}{comma}\n    ),\n]\n")
        );
    }
}

#[test]
fn elsewhere_the_usual_rule_holds() {
    // Two arguments.
    assert_eq!(formatted("X = a[write(b, c,)]\n"), "X = a[write(b, c)]\n");
    assert_eq!(
        formatted("X = a[write(b, c  # c\n)]\n"),
        "X = a[\n    write(\n        b,\n        c,  # c\n    ),\n]\n"
    );
    // Not in the brackets after a name.
    assert_eq!(formatted("X = write(b,)\n"), "X = write(b)\n");
    assert_eq!(formatted("X = f(write(b,))\n"), "X = f(write(b))\n");
    assert_eq!(
        formatted("X = [write(b  # c\n)]\n"),
        "X = [\n    write(\n        b,  # c\n    ),\n]\n"
    );
    // Another name.
    assert_eq!(formatted("X = a[read(b,)]\n"), "X = a[read(b)]\n");
}
