//! Spaces and tabs at the end of a `#` comment go (1.N3). What stands in block comments,
//! documentation and strings stays as written.
//! @spec FR-1

mod formatting;
mod support;

use formatting::formatted;
use support::parsed;
use syntax::format;

#[test]
fn behind_code_on_its_own_line_and_in_brackets() {
    for (text, expected) in [
        ("X = 1  # a   \n", "X = 1  # a\n"),
        ("X = 1  # a\t\t\n", "X = 1  # a\n"),
        ("X = 1  # a \t \n", "X = 1  # a\n"),
        ("# a   \nX = 1\n", "# a\nX = 1\n"),
        ("X = 1\n# a\t\n", "X = 1\n# a\n"),
        ("X = 1  # a   ", "X = 1  # a\n"),
        ("X = 1  # a   \r\nY = 2\r\n", "X = 1  # a\nY = 2\n"),
        (
            "X = [  # a  \n    1,  # b\t\n    # c   \n]\n",
            "X = [  # a\n    1,  # b\n    # c\n]\n",
        ),
        (
            "fn f():\n    pass  # a  \n    # b  \n",
            "fn f():\n    pass  # a\n    # b\n",
        ),
    ] {
        assert_eq!(formatted(text), expected, "{text:?}");
        // So `fmt --check` reports the file.
        assert_ne!(format(&parsed(text)).unwrap(), text);
    }
}

#[test]
fn a_bare_hash() {
    for (text, expected) in [
        ("#   \nX = 1\n", "#\nX = 1\n"),
        ("X = 1  #\t\n", "X = 1  #\n"),
        ("X = [\n    1,  #  \n]\n", "X = [\n    1,  #\n]\n"),
        ("X = 1\n#[ a ]# # b   \n", "X = 1\n#[ a ]# # b\n"),
    ] {
        assert_eq!(formatted(text), expected, "{text:?}");
    }
}

#[test]
fn other_spaces_stay() {
    for text in [
        // Only spaces and tabs go, no other white space.
        "X = 1  # a\u{a0}\n",
        "X = 1  # a\u{3000}\n",
        "#[ a   \n  b\t\n]#\nX = 1\n",
        "$[\n  a   \n]$\nX = 1\n",
        "X = \"\"\"a   \nb\t\n\"\"\"\n",
        "X = \"# a   \"\n",
    ] {
        assert_eq!(formatted(text), text, "{text:?}");
    }
}
