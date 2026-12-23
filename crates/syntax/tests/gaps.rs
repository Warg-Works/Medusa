//! Which empty lines around comments go and which stay (1.N3).
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};

/// Every order of up to five lines, each a comment or empty.
fn comments_and_gaps() -> impl Iterator<Item = Vec<&'static str>> {
    (0..=5_u32).flat_map(|count| {
        (0..1_u32 << count).map(move |bits| {
            (0..count)
                .map(|at| if bits >> at & 1 == 1 { "# note" } else { "" })
                .collect()
        })
    })
}

/// What stays of them: one empty line in a row and none at the start, or none at the end as well.
fn kept(lines: &[&str], end: bool) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in lines {
        if !line.is_empty() || out.last().is_some_and(|last| !last.is_empty()) {
            out.push(line);
        }
    }
    if !end && out.last().is_some_and(|last| last.is_empty()) {
        out.pop();
    }
    out.iter().map(|line| format!("{line}\n")).collect()
}

fn joined(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn indented(text: &str) -> String {
    text.lines()
        .map(|line| match line {
            "" => "\n".to_string(),
            line => format!("    {line}\n"),
        })
        .collect()
}

#[test]
fn a_block_loses_only_the_empty_line_at_its_start() {
    // The example of the review of M2.
    assert_eq!(
        formatted(
            "fn main():\n\n    # Read the grades.\n\n    # They come from the last run.\n    grades = [1, 2, 3]\n"
        ),
        "fn main():\n    # Read the grades.\n\n    # They come from the last run.\n    grades = [1, 2, 3]\n"
    );
    for lines in comments_and_gaps() {
        for (header, first) in [
            ("fn f():\n", "x = 1\n"),
            ("fn f():\n", "if x:\n        pass\n"),
            ("record R:\n", "a: int\n"),
            ("enum E:\n", "A = 1\n"),
        ] {
            let text = |lines: &str| format!("{header}{}    {first}", indented(lines));
            assert_eq!(
                formatted(&text(&joined(&lines))),
                text(&kept(&lines, true)),
                "{header}{lines:?}"
            );
        }
    }
}

#[test]
fn an_empty_line_before_elif_and_else_goes_and_one_between_their_comments_stays() {
    for lines in comments_and_gaps() {
        for branch in ["elif b:", "else:"] {
            let text = |before: &str, after: &str| {
                format!("if a:\n    x = 1\n{before}{branch}\n{after}    y = 1\n")
            };
            assert_eq!(
                formatted_inside(&text(&joined(&lines), &indented(&joined(&lines)))),
                text(&kept(&lines, false), &indented(&kept(&lines, true))),
                "{branch} {lines:?}"
            );
        }
    }
    // Comments of the block before keep the empty line between them and the block.
    let text = "if a:\n    x = 1\n\n    # in the if\n\n    # also\n# before else\n\n# also\nelse:\n    y = 1\n";
    assert_eq!(formatted_inside(text), text);
}

#[test]
fn a_declaration_with_a_block_keeps_only_the_comments_that_touch_it() {
    for (text, expected) in [
        // The head of a file is no comment of its first function.
        (
            "# Copyright 2026\n\nfn f():\n    pass\n",
            "# Copyright 2026\n\nfn f():\n    pass\n",
        ),
        (
            "# head\n\n# of f\nfn f():\n    pass\n",
            "# head\n\n# of f\nfn f():\n    pass\n",
        ),
        (
            "X = 1\n# of X\n\nfn f():\n    pass\n",
            "X = 1\n# of X\n\nfn f():\n    pass\n",
        ),
        (
            "X = 1\n# a\n# b\nfn f():\n    pass\n",
            "X = 1\n\n# a\n# b\nfn f():\n    pass\n",
        ),
        // Behind the block the empty line comes first, whatever follows.
        (
            "fn f():\n    pass\n# a\n\n# b\nX = 1\n",
            "fn f():\n    pass\n\n# a\n\n# b\nX = 1\n",
        ),
        (
            "fn f():\n    pass\n# a\n\n# b\nfn g():\n    pass\n",
            "fn f():\n    pass\n\n# a\n\n# b\nfn g():\n    pass\n",
        ),
        (
            "fn f():\n    pass\n    # in f\n# a\n\nX = 1\n",
            "fn f():\n    pass\n    # in f\n\n# a\n\nX = 1\n",
        ),
    ] {
        assert_eq!(formatted(text), expected, "{text}");
    }
}
