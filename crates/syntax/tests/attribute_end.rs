//! A missing declaration is marked right behind the last attribute, not where the next line is.
//! @spec FR-1, NFR-2

mod support;

use support::{message, problems};

#[test]
fn at_the_end_of_the_file() {
    for (text, place) in [
        ("@a\n@b\n", "M1012 2:3-"),
        ("@a\n@b", "M1012 2:3-"),
        ("@a\n@b\n\n", "M1012 2:3-"),
        ("@a\n@b\n\n\n\n\n", "M1012 2:3-"),
        ("@a\n@b\n\n# c\n\n", "M1012 2:3-"),
        ("@a\n@b # c\n\n", "M1012 2:3-"),
        ("@a\r\n@b\r\n\r\n", "M1012 2:3-"),
        ("@a\n\n\n", "M1012 1:3-"),
        ("@a(1)\n\n", "M1012 1:6-"),
        ("@a.b\n\n", "M1012 1:5-"),
        ("X = 1\n@a\n\n", "M1012 2:3-"),
    ] {
        let found = problems(text);
        assert_eq!(found.len(), 1, "{found:?} for {text:?}");
        assert!(found[0].starts_with(place), "{found:?} for {text:?}");
        assert!(message(text).contains("declaration"), "{}", message(text));
    }
}

#[test]
fn before_a_line_of_another_depth() {
    for (text, place) in [
        ("record R:\n    x: int\n    @a\nY = 1\n", "M1012 3:7-"),
        (
            "record R:\n    x: int\n    @a\n    @b\n\n\nY = 1\n",
            "M1012 4:7-",
        ),
        (
            "component C:\n    public:\n        @a\n\n\nX = 1\n",
            "M1012 3:11-",
        ),
    ] {
        let found = problems(text);
        assert_eq!(found.len(), 1, "{found:?} for\n{text}");
        assert!(found[0].starts_with(place), "{found:?} for\n{text}");
    }
}
