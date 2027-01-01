//! Blocks, brackets, prefixes and right associative operators nest 128 levels deep. What stands
//! in the innermost level is none of its own (1.1).
//! @spec FR-1, NFR-2

mod support;

use support::{parsed, problems};

/// Expects one message about the limit, and with `place` that it starts at this line, at one of
/// these columns: that of the first bracket or prefix too many, or of the name in front of it.
fn too_deep(text: &str, place: Option<(usize, [usize; 2])>) {
    let found = problems(text);
    assert_eq!(found.len(), 1, "{found:?} in\n{text}");
    assert!(found[0].starts_with("M1013 "), "{found:?} in\n{text}");
    if let Some((line, columns)) = place {
        let starts = columns.map(|column| format!("M1013 {line}:{column}-"));
        assert!(
            starts.iter().any(|start| found[0].starts_with(start)),
            "{found:?} is none of {starts:?}"
        );
    }
    let message = &parsed(text).diagnostics[0].message;
    assert!(message.contains("128"), "{message}");
}

fn nested(open: &str, close: &str, count: usize) -> String {
    format!("X = {}a{}\n", open.repeat(count), close.repeat(count))
}

#[test]
fn brackets_and_prefixes() {
    for (open, close, bracket) in [
        ("(", ")", 0),
        ("[", "]", 0),
        ("{", "}", 0),
        ("f(", ")", 1),
        ("a[", "]", 1),
        ("-", "", 0),
        ("not ", "", 0),
    ] {
        assert_eq!(problems(&nested(open, close, 128)), [""; 0], "{open}");
        // The 129th one is the first too many.
        let column = "X = ".len() + 128 * open.len() + 1;
        too_deep(
            &nested(open, close, 129),
            Some((1, [column, column + bracket])),
        );
    }
    // Brackets with nothing in them count as well.
    let empty = |count: usize| format!("X = {}{}\n", "(".repeat(count), ")".repeat(count));
    assert_eq!(problems(&empty(128)), [""; 0]);
    too_deep(&empty(129), Some((1, [133, 133])));
}

#[test]
fn right_associative_operators() {
    for operator in ["a ** ", "x => ", "a if b else "] {
        assert_eq!(problems(&nested(operator, "", 128)), [""; 0], "{operator}");
        too_deep(&nested(operator, "", 129), None);
    }
}

#[test]
fn type_arguments() {
    let text = |count: usize| format!("alias A = {}T{}\n", "G[".repeat(count), "]".repeat(count));
    assert_eq!(problems(&text(128)), [""; 0]);
    let column = "alias A = ".len() + 128 * 2 + 1;
    too_deep(&text(129), Some((1, [column, column + 1])));
}

/// A `case` stands in two blocks, that of the function and that of the `match`.
#[test]
fn patterns() {
    for (open, bracket) in [("(", 0), ("P(", 1)] {
        let text = |count: usize| {
            format!(
                "fn f():\n    match a:\n        case {}x{}:\n            pass\n",
                open.repeat(count),
                ")".repeat(count)
            )
        };
        assert_eq!(problems(&text(126)), [""; 0], "{open}");
        let column = "        case ".len() + 126 * open.len() + 1;
        too_deep(&text(127), Some((3, [column, column + bracket])));
    }
}

/// `count` blocks, one in another, with `line` in the innermost.
fn blocks(count: usize, line: &str) -> String {
    let mut text = String::from("fn a():\n");
    for depth in 1..count {
        text += &format!("{}loop:\n", "    ".repeat(depth));
    }
    text + &format!("{}{line}\nfn b():\n    pass\n", "    ".repeat(count))
}

#[test]
fn blocks_alone_and_with_a_bracket() {
    assert_eq!(problems(&blocks(128, "pass")), [""; 0]);
    too_deep(&blocks(129, "pass"), None);
    assert_eq!(problems(&blocks(127, "x = (a)")), [""; 0]);
    assert_eq!(problems(&blocks(128, "x = a")), [""; 0]);
    for line in ["x = (a)", "x = [a]", "x = f(a)", "x = -a"] {
        too_deep(&blocks(128, line), None);
        // What follows is still read.
        let tree = format!("{:?}", parsed(&blocks(128, line)).tree);
        assert!(tree.contains("(Function fn b"), "{line}");
    }
}
