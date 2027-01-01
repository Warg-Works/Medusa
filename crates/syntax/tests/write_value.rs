//! Only `write (` with one unnamed argument, directly in the brackets after a name, can hold a
//! type. Everything else is a call with values (Appendix A).
//! @spec FR-1, NFR-2

mod formatting;
mod support;

use formatting::formatted;
use std::time::{Duration, Instant};
use support::{outline, parsed, problems, statement};

/// `@` stands for the name that is called. With `write` the tree is that of any other name, and
/// the layout keeps both the tree and the spaces.
fn is_a_call(text: &str) {
    let [write, other] = ["write", "other"].map(|name| format!("{}\n", text.replace('@', name)));
    let expected = outline(&other).replace("other", "write");
    assert_eq!(outline(&write), expected, "{write}");
    assert_eq!(formatted(&write), write);
    assert_eq!(outline(&formatted(&write)), expected, "{write}");
}

#[test]
fn a_call_with_values_has_the_tree_of_any_call() {
    for text in [
        "X = table[@(shared [1], 0)]",
        "X = table[@(shared [1],)]",
        "X = table[@(shared [1], x)]",
        "X = table[@(k=shared [1])]",
        "X = table[k=@(shared [1], 0)]",
        "X = table[0, @(shared [1], 0)]",
        "X = table[@(shared [1] for x in xs)]",
        "X = table[@(b)(shared [1])]",
        "X = table[f(@(shared [1]))]",
        "X = table[@([shared [1]][0], 1)]",
        "alias A[N: int = @(shared [1], 0)] = Box[N]",
    ] {
        is_a_call(text);
    }
    // The inner call does not stand directly in the brackets.
    let text = "X = table[write(@(shared [1], 0))]\n";
    assert_eq!(
        outline(&text.replace('@', "write")),
        outline(&text.replace('@', "other")).replace("other", "write")
    );
    assert_eq!(
        statement("table[write(shared [1], 0)] = 1"),
        statement("table[other(shared [1], 0)] = 1").replace("other", "write")
    );
}

#[test]
fn a_type_is_refused_where_only_a_value_can_stand() {
    for (text, expected) in [
        ("X = a[write(k=dyn T)]\n", "M1012 1:15-1:18"),
        ("X = a[write(dyn T, 0)]\n", "M1012 1:13-1:16"),
        ("X = a[write(dyn T,)]\n", "M1012 1:13-1:16"),
        ("X = a[k=write(dyn T)]\n", "M1012 1:15-1:18"),
        ("alias A[T=write(dyn Trait)] = T\n", "M1012 1:17-1:20"),
        ("X = a[write(b)(dyn T)]\n", "M1012 1:16-1:19"),
        ("X = a[write.b(dyn T)]\n", "M1012 1:15-1:18"),
    ] {
        assert_eq!(problems(text), [expected], "{text}");
    }
}

#[test]
fn one_unnamed_argument_can_still_be_a_type() {
    for text in [
        "alias A = G[write(dyn T)]\n",
        "alias A = G[int, write(dyn T)]\n",
        "X = a[write(dyn T)]\n",
    ] {
        assert_eq!(problems(text), [""; 0], "{text}");
    }
}

#[test]
fn spaces_do_not_choose_the_meaning() {
    let expected = outline("X = table[write(shared [1], 0)]\n");
    for text in [
        "X = table[write (shared [1], 0)]\n",
        "X = table[write   (shared  [1],0)]\n",
        "X = table[write(\n    shared [1],\n    0)]\n",
    ] {
        assert_eq!(outline(text), expected, "{text}");
        assert_eq!(formatted(text), "X = table[write(shared [1], 0)]\n");
    }
}

fn time(text: &str) -> Duration {
    let start = Instant::now();
    assert!(!parsed(text).has_errors());
    start.elapsed()
}

#[test]
fn time_grows_with_the_length_only() {
    for (open, count) in [("write(", 120), ("a[write(", 60)] {
        let close = if open.starts_with('a') { ")]" } else { ")" };
        let text = format!("X = a[{}b{}]\n", open.repeat(count), close.repeat(count));
        assert!(time(&text) < Duration::from_secs(1), "{open}");
    }
    let list = |count: usize| format!("X = a[{}]\n", "write(shared [1], 0), ".repeat(count));
    let (short, long) = (time(&list(1_000)), time(&list(12_000)));
    assert!(
        long < short * 40 + Duration::from_millis(50),
        "{short:?} and {long:?}"
    );
}
