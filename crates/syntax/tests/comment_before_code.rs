//! A block comment in front of code on the same line hides neither the start of a block, nor a
//! branch, nor a declaration (1.N3).
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};

const COMMENTS: [&str; 2] = ["#[ a ]#", "#[ a ]# #[ b ]#"];

#[test]
fn the_empty_line_at_the_start_of_a_block_goes() {
    for comment in COMMENTS {
        for (header, code) in [
            ("fn f():", "x = 1"),
            ("fn f():", "if x:\n        pass"),
            ("record R:", "a: int"),
            ("enum E:", "A = 1"),
            ("trait T:", "fn area() -> f32"),
        ] {
            let expected = format!("{header}\n    {comment} {code}\n");
            for empty in ["\n", "\n\n"] {
                assert_eq!(
                    formatted(&format!("{header}\n{empty}    {comment} {code}\n")),
                    expected
                );
            }
        }
        assert_eq!(
            formatted_inside(&format!("if a:\n\n    {comment} x = 1")),
            format!("if a:\n    {comment} x = 1\n")
        );
    }
}

#[test]
fn no_empty_line_stands_before_else_or_elif() {
    for comment in COMMENTS {
        for branch in ["else:", "elif b:"] {
            let text =
                |empty: &str| format!("if a:\n    x = 1\n{empty}{comment} {branch}\n    y = 1\n");
            for empty in ["\n", "\n\n"] {
                assert_eq!(formatted_inside(&text(empty)), text(""));
            }
        }
    }
}

#[test]
fn a_declaration_with_a_block_gets_its_empty_line() {
    for comment in COMMENTS {
        for declaration in [
            "fn g():\n    pass\n",
            "public fn g():\n    pass\n",
            "record G:\n    a: int\n",
            "enum G:\n    A = 1\n",
        ] {
            for before in ["X = 1\n", "fn f():\n    pass\n"] {
                let expected = format!("{before}\n{comment} {declaration}");
                for empty in ["", "\n", "\n\n"] {
                    assert_eq!(
                        formatted(&format!("{before}{empty}{comment} {declaration}")),
                        expected
                    );
                }
            }
        }
    }
}

#[test]
fn the_other_empty_lines_stay_as_they_were() {
    // None at the beginning of a file.
    assert_eq!(formatted("\n#[ a ]# X = 1\n"), "#[ a ]# X = 1\n");
    for text in [
        "#[ a ]# X = 1\n#[ b ]# Y = 2\n",
        "X = 1\n\n#[ a ]# Y = 2\n",
        "fn f():\n    #[ a ]#\n\n    x = 1\n",
        "fn f():\n    x = 1\n\n    #[ a ]# y = 1\n",
    ] {
        assert_eq!(formatted(text), text);
    }
}
