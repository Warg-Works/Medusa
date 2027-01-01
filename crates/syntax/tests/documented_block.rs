//! A block that holds only detached documentation is empty (1.1, 1.12).
//! @spec FR-1, NFR-2

mod support;

use support::{parsed, problems};

/// A header, the indentation of its block and the message at its colon.
const BLOCKS: [(&str, &str, &str); 7] = [
    ("record R:\n", "    ", "M1006 1:9-1:10"),
    ("enum E:\n", "    ", "M1006 1:7-1:8"),
    ("trait T:\n", "    ", "M1006 1:8-1:9"),
    ("component C:\n", "    ", "M1006 1:12-1:13"),
    ("public:\n", "    ", "M1006 1:7-1:8"),
    ("component C:\n    public:\n", "        ", "M1006 2:11-2:12"),
    ("record R:\n    a: int\nenum E:\n", "    ", "M1006 3:7-3:8"),
];

/// The warning at a documentation `$[ a ]$` in this line and at this indentation.
fn warning(line: usize, indent: &str) -> String {
    let column = indent.len() + 1;
    format!("M1014 {line}:{column}-{line}:{}", column + 7)
}

#[test]
fn it_is_named_at_the_colon_beside_the_warning() {
    for (header, indent, empty) in BLOCKS {
        let first = header.lines().count() + 1;
        for count in [1, 2] {
            let documentation: String = ["a", "b"][..count]
                .iter()
                .map(|name| format!("{indent}$[ {name} ]$\n"))
                .collect();
            let mut expected = vec![empty.to_string()];
            expected.extend((0..count).map(|at| warning(first + at, indent)));
            // At the end of the file, and with a declaration behind it.
            for behind in ["", "X = 1\n", "\nX = 1\n"] {
                let text = format!("{header}{documentation}{behind}");
                assert_eq!(problems(&text), expected, "{text}");
                assert!(parsed(&text).has_errors(), "{text}");
            }
        }
    }
}

#[test]
fn with_a_member_behind_it_only_the_warning_is_left() {
    for (header, member) in [
        ("record R:\n", "a: int"),
        ("enum E:\n", "A = 1"),
        ("trait T:\n", "fn area() -> f32"),
        ("component C:\n", "a: int"),
        ("public:\n", "X = 1"),
    ] {
        let text = format!("{header}    $[ a ]$\n\n    {member}\n");
        assert_eq!(problems(&text), [warning(2, "    ")], "{text}");
        assert!(!parsed(&text).has_errors(), "{text}");
    }
}
