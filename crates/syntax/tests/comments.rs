//! The formatter keeps every comment, and keeps it at its place (D-31).
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};

#[test]
fn a_comment_at_the_end_of_a_line_stays_there() {
    assert_eq!(
        formatted_inside("x = 1 # a\ny = 2        # b"),
        "x = 1  # a\ny = 2  # b\n"
    );
    assert_eq!(
        formatted_inside("if a: # b\n    pass # c\nelse: # d\n    pass"),
        "if a:  # b\n    pass  # c\nelse:  # d\n    pass\n"
    );
}

#[test]
fn a_comment_on_its_own_line_stands_as_deep_as_the_next_line() {
    assert_eq!(
        formatted("# a\n\n\n# b\nX = 1\n  # c\nfn f():\n# d\n    x = 1\n      # e\n    y = 1\n"),
        "# a\n\n# b\nX = 1\n\n# c\nfn f():\n    # d\n    x = 1\n    # e\n    y = 1\n"
    );
}

#[test]
fn a_comment_after_a_block_belongs_to_the_block_of_its_column() {
    let text = "fn f():\n    if a:\n        x = 1\n        # in the if\n    # in the function\n\n# in the file\nfn g():\n    pass\n    # in g\n";
    assert_eq!(formatted(text), text);
    let text = "if a:\n    x = 1\n    # in the if\n# before else\nelse:\n    y = 1\n";
    assert_eq!(formatted_inside(text), text);
}

#[test]
fn a_comment_in_brackets_keeps_them_broken() {
    assert_eq!(
        formatted_inside("x = [ # a\n 1, # b\n # c\n 2\n # d\n]"),
        "x = [  # a\n    1,  # b\n    # c\n    2,\n    # d\n]\n"
    );
    assert_eq!(
        formatted_inside("x = f(\n    # a\n)"),
        "x = f(\n    # a\n)\n"
    );
    // Also around the brackets it stands in.
    assert_eq!(
        formatted_inside("x = f(1, g(2, # a\n 3), 4)"),
        "x = f(\n    1,\n    g(\n        2,  # a\n        3,\n    ),\n    4,\n)\n"
    );
    assert_eq!(
        formatted_inside("x = (a # b\n + c # d\n)"),
        "x = (\n    a  # b\n    + c  # d\n)\n"
    );
}

#[test]
fn a_block_comment_stays_between_its_neighbors() {
    assert_eq!(
        formatted_inside("x = f(#[ a ]# 1,2 #[ b ]# )"),
        "x = f(#[ a ]# 1, 2 #[ b ]#)\n"
    );
    // Also at the end of a line, where only a # comment gets two spaces.
    assert_eq!(formatted_inside("x = 1   #[ a ]#"), "x = 1 #[ a ]#\n");
    // Its inner lines stay as they are.
    assert_eq!(formatted("#[ a\n  b ]#\nX=1\n"), "#[ a\n  b ]#\nX = 1\n");
}

#[test]
fn documentation_stays_as_written() {
    let text = "$[\n  Text   with $[0, 1]$\n\n    code\n]$\nfn f():\n    pass\n\nrecord R:\n    $[ a ]$\n    a: int\n";
    assert_eq!(formatted(text), text);
}

/// A comment after each token of a file, one at a time. None is lost, and the
/// result is stable, which `formatted` checks.
#[test]
fn no_comment_is_ever_lost() {
    let text = "import a.b\n\n@test(1)\npublic fn f[T](a: int, *, b: T = 1) -> int?\nwhere effects none:\n    x: list[int] = [1, -2, (a,)]\n    if a.b(c=1) and not x[0 to 1]:\n        x, y = y, {a: 1, b: [i for i in x if i]}\n    elif a:\n        pass\n    else:\n        g()\n    z = match a:\n        case P(x=1, _) | 2 => y => 1\n    launch f(a) on gpu grid=(1, 1, 1)\n    return a if b else c\n\nrecord R:\n    a: int\n    where a > 1\n    and a < 3\n\nenum E:\n    A = 1\n    B(a: int)\n";
    assert_eq!(formatted(text), text);
    let ends: Vec<usize> = {
        let tree = support::parsed(text).tree;
        let ends = tree.tokens().filter(|token| !token.text().is_empty());
        ends.map(|token| token.range().end as usize).collect()
    };
    for end in ends {
        for comment in ["#[ note ]#", " # note\n"] {
            let changed = format!("{}{comment}{}", &text[..end], &text[end..]);
            // A line comment outside of brackets cuts its line, which can be a mistake.
            if support::parsed(&changed).has_errors() {
                continue;
            }
            let out = formatted(&changed);
            assert_eq!(out.matches("note").count(), 1, "{changed}\nbecame\n{out}");
        }
    }
}
