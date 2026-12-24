//! In an index `write (` begins a call. The same node holds an access before a type in parentheses,
//! which only the meaning of the names tells apart (Appendix A).
//! @spec FR-1

mod formatting;
mod support;

use formatting::formatted;
use support::{expression, message, outline, problems, statement};

/// The outline of what stands between the brackets of `a[...]`.
fn index(text: &str) -> String {
    let outline = expression(&format!("a[{text}]"));
    outline
        .strip_prefix("(Chain a (Brackets [ ")
        .and_then(|rest| rest.strip_suffix(" ]))"))
        .unwrap_or_else(|| panic!("{outline}"))
        .to_string()
}

/// `write` reads like any other name wherever a value can call it.
#[test]
fn a_call_of_write_is_the_call_of_a_name() {
    for call in [
        "@()",
        "@(0)",
        "@(b)",
        "@(b, 1)",
        "@(b,)",
        "@(k=1)",
        "@('text')",
        "@(b + 1)",
        "@(f(b))",
        "@(b)(c)",
        "@(b).c",
        "@(b)?",
        "@(b)[0]",
        "@(i for i in b)",
        "@(x => x)",
        "@(0) + 1",
        "@(0) to @(1)",
        "@(0) to",
        "@(b) is None",
        "@(0) if b else @(1)",
        "b, @(0)",
        "K=@(0)",
        "(@(0), 1)",
        "b + @(0)",
    ] {
        let expected = index(&call.replace('@', "name")).replace("name", "write");
        assert_eq!(index(&call.replace('@', "write")), expected, "{call}");
    }
    assert_eq!(index("write()"), "(Chain write (Arguments ( )))");
    assert_eq!(index("write(0)"), "(Chain write (Arguments ( 0 )))");
}

#[test]
fn a_place_after_on_can_call_write() {
    for text in [
        "on gpu[@(0)]:\n    pass",
        "launch f(a) on gpu[@(b)] grid=(1, 1, 1)",
        "parallel for i in xs on dev.all[@()]:\n    pass",
        "a[@(0)] = 1",
        "a[@(b)] += 1",
    ] {
        assert_eq!(
            statement(&text.replace('@', "write")),
            statement(&text.replace('@', "name")).replace("name", "write"),
            "{text}"
        );
    }
}

#[test]
fn spaces_and_lines_do_not_choose_the_meaning() {
    for inner in ["", "0", "b", "dyn T"] {
        let expected = index(&format!("write({inner})"));
        for gap in [" ", "   ", "\n    ", "  # note\n    ", " #[ note ]# "] {
            assert_eq!(index(&format!("write{gap}({inner})")), expected, "{gap:?}");
        }
    }
}

#[test]
fn the_parentheses_after_write_can_hold_a_type() {
    for (text, expected) in [
        ("write (T)", "(Chain write (Arguments ( T )))"),
        ("write (T)?", "(Chain write (Arguments ( T )) ?)"),
        (
            "write (A | B)",
            "(Chain write (Arguments ( (Binary A | B) )))",
        ),
        (
            "write (A) | B",
            "(Binary (Chain write (Arguments ( A ))) | B)",
        ),
        (
            "write (int??)",
            "(Chain write (Arguments ( (Chain int ??) )))",
        ),
        (
            "write (dyn T)",
            "(Chain write (Arguments ( (DynType dyn T) )))",
        ),
        (
            "write ((dyn T))",
            "(Chain write (Arguments ( (Paren ( (DynType dyn T) )) )))",
        ),
        (
            "write (shared[T])",
            "(Chain write (Arguments ( (Chain shared (Brackets [ T ])) )))",
        ),
        (
            "write (fn(int) -> int)?",
            "(Chain write (Arguments ( (FunctionType fn (Parameters ( int )) -> int) )) ?)",
        ),
        (
            "write (write fn() -> int)",
            "(Chain write (Arguments ( (FunctionType write fn (Parameters ( )) -> int) )))",
        ),
    ] {
        assert_eq!(index(text), expected, "{text}");
        // The same where only types can stand.
        assert_eq!(
            outline(&format!("alias A = G[{text}]\n")),
            format!("(Alias alias A = (Chain G (Brackets [ {expected} ])))"),
            "{text}"
        );
    }
}

#[test]
fn without_parentheses_write_states_the_access_of_a_type() {
    for (text, expected) in [
        ("write T", "(Parameter write T)"),
        ("write T[U]", "(Parameter write (Chain T (Brackets [ U ])))"),
        ("write T?", "(Parameter write (Chain T ?))"),
        ("write A | B", "(Parameter write (Binary A | B))"),
        ("write dyn T", "(Parameter write (DynType dyn T))"),
        (
            "write shared[T]",
            "(Parameter write (Chain shared (Brackets [ T ])))",
        ),
        // Before `fn` the word belongs to the callable type.
        (
            "write fn(int) -> int",
            "(FunctionType write fn (Parameters ( int )) -> int)",
        ),
    ] {
        assert_eq!(index(text), expected, "{text}");
    }
}

#[test]
fn what_no_argument_can_be_is_still_a_mistake() {
    for (text, expected) in [
        ("X = a[write(rows: 1)]\n", "M1012 1:17-1:18"),
        ("X = a[write(to 2)]\n", "M1012 1:13-1:15"),
        ("X = a[write(write T)]\n", "M1012 1:19-1:20"),
        ("X = a[write(*T)]\n", "M1012 1:13-1:14"),
        // Any other call still holds values only.
        ("X = a[read(dyn T)]\n", "M1012 1:12-1:15"),
        ("X = f(write(dyn T))\n", "M1012 1:13-1:16"),
    ] {
        assert_eq!(problems(text), [expected], "{text}");
    }
    assert!(message("X = a[write(to 2)]\n").contains("an expression"));
}

/// Both meanings have one layout, that of a call, as an index and type arguments have.
#[test]
fn the_layout_is_that_of_a_call() {
    for (text, expected) in [
        ("X = a[write (0)]\n", "X = a[write(0)]\n"),
        ("X = a[write( )]\n", "X = a[write()]\n"),
        (
            "alias A = G[write (dyn T)]\n",
            "alias A = G[write(dyn T)]\n",
        ),
        ("alias A = G[write   T]\n", "alias A = G[write T]\n"),
    ] {
        assert_eq!(formatted(text), expected);
    }
}
