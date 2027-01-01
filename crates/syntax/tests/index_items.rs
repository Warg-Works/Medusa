//! An index and type arguments hold no comprehension. A comprehension stands in brackets of its
//! own (Appendix A).
//! @spec FR-1, NFR-2

mod formatting;
mod support;

use formatting::formatted;
use support::{problems, problems_inside};

#[test]
fn a_comprehension_is_refused_at_its_for() {
    for (text, expected) in [
        ("X = a[x for x in y]\n", "M1012 1:9-1:12"),
        ("X = a[x for x in y if x]\n", "M1012 1:9-1:12"),
        ("X = a[0, x for x in y]\n", "M1012 1:12-1:15"),
        ("X = a[k=x for x in y]\n", "M1012 1:11-1:14"),
        ("alias A = G[x for x in y]\n", "M1012 1:15-1:18"),
        ("alias A = G[x for x in y, int]\n", "M1012 1:15-1:18"),
    ] {
        assert_eq!(problems(text), [expected], "{text}");
    }
    for text in ["a[x for x in y] = 1", "a[x for x in y] += 1"] {
        assert_eq!(problems_inside(text), ["M1012 2:9-2:12"], "{text}");
    }
}

#[test]
fn also_a_parallel_one() {
    for (before, columns) in [("X = a[x ", [9, 18]), ("alias A = G[x ", [15, 24])] {
        let text = format!("{before}parallel for x in y]\n");
        let found = problems(&text);
        assert_eq!(found.len(), 1, "{found:?} for {text}");
        // At the word `parallel` or at `for`.
        let starts = columns.map(|column| format!("M1012 1:{column}-"));
        assert!(
            starts.iter().any(|start| found[0].starts_with(start)),
            "{found:?} for {text}"
        );
    }
}

#[test]
fn a_comprehension_in_its_own_brackets_is_legal() {
    for text in [
        "X = a[[x for x in y]]\n",
        "X = a[f(x for x in y)]\n",
        "X = a[(x for x in y)]\n",
        "X = a[{x for x in y}]\n",
        "X = a[[f(x) parallel for x in xs on gpu]]\n",
        "X = a[x if c else y]\n",
        "X = [x for x in y]\n",
        "X = f(x for x in y)\n",
    ] {
        assert_eq!(formatted(text), text);
    }
}
