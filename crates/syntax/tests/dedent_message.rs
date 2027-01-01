//! A line that is less indented than its block is told that no open block has its indentation.
//! @spec FR-1, NFR-2

mod support;

use support::{message, problems};

#[test]
fn a_line_between_two_depths_is_told_what_is_wrong() {
    for (text, place) in [
        ("fn a():\n    x = 1\n   y = 2\n", "M1005 3:1-3:4"),
        ("fn a():\n    x = 1\n y = 2\n", "M1005 3:1-3:2"),
        (
            "fn a():\n    loop:\n        x = 1\n      y = 2\n    z = 3\n",
            "M1005 4:1-4:7",
        ),
        (
            "fn a():\n    loop:\n        pass\n   y = 2\n",
            "M1005 4:1-4:4",
        ),
    ] {
        assert_eq!(problems(text), [place], "{text}");
        let said = message(text);
        assert!(
            said.to_lowercase()
                .contains("no open block has this indentation"),
            "{said} for\n{text}"
        );
        assert!(!said.contains("without a block header"), "{said}");
    }
}

#[test]
fn a_line_that_is_deeper_keeps_the_old_message() {
    for text in [
        "fn a():\n    x = 1\n        y = 2\n",
        "fn a():\n    loop:\n        pass\n    x = 1\n      y = 2\n",
        "X = 1\n    Y = 2\n",
    ] {
        let said = message(text);
        assert!(
            said.contains("Unexpected indentation without a block header"),
            "{said} for\n{text}"
        );
    }
}
