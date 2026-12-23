//! Lines, blocks, brackets, comments and documentation divide a file as 1.1 and 1.12 say.
//! @spec FR-1, NFR-2

mod support;

use report::Severity;
use support::{message, outline, parsed, problems, problems_inside};

const TWO: &str = "(Function fn a (Parameters ( )) (Suite : (Pass pass))) \
                   (Function fn b (Parameters ( )) (Suite : (Pass pass)))";

#[test]
fn empty_and_comment_lines_do_not_count() {
    for text in [
        "fn a():\n    pass\nfn b():\n    pass\n",
        "\n\nfn a():\n\n\n    pass\n\n\nfn b():\n    pass\n\n",
        "# x\nfn a(): # x\n# x\n        # x\n    pass # x\n  # x\nfn b():\n    pass\n",
        "fn a():\n    pass\n   \nfn b():\n    pass\n   ",
        "fn a():\n#[ x\n  y ]#\n    pass\nfn b(): #[ x ]#\n    pass\n",
        "fn a():\n\t\n    pass\n\t# x\nfn b():\n    pass\n",
    ] {
        assert_eq!(outline(text), TWO, "{text:?}");
    }
}

#[test]
fn blocks_end_together() {
    assert_eq!(
        outline("fn a():\n    loop:\n        loop:\n            pass\n    pass\n"),
        "(Function fn a (Parameters ( )) (Suite : (Loop loop (Suite : (Loop loop \
         (Suite : (Pass pass))))) (Pass pass)))"
    );
}

#[test]
fn a_tab_cannot_indent() {
    // Every line with a tab is named, and the rest of the file is still read.
    assert_eq!(
        problems("fn a():\n\tx = 1\n\ty = 2\nfn b():\n    \tz = 3\n"),
        ["M1004 2:1-2:2", "M1004 3:1-3:2", "M1004 5:5-5:6"]
    );
    assert_eq!(problems("fn a():\n\t\tpass\n"), ["M1004 2:1-2:3"]);
    // Elsewhere it is a space.
    assert_eq!(outline("X\t=\t1\t\n"), "(Constant X = 1)");
}

#[test]
fn a_block_is_four_spaces_deeper() {
    // One message for the block, not one for each of its lines.
    assert_eq!(problems("fn a():\n  x = 1\n  y = 2\n"), ["M1005 2:1-2:3"]);
    assert_eq!(
        problems("fn a():\n        x = 1\n        y = 2\n"),
        ["M1005 2:1-2:9"]
    );
    assert!(message("fn a():\n  x = 1\n").contains("4 spaces"));
    assert_eq!(
        problems_inside("x = 1\n    y = 2\n    z = 3\nw = 4"),
        ["M1005 3:1-3:9"]
    );
    assert_eq!(
        problems("fn a():\n    loop:\n        x = 1\n      y = 2\n    z = 3\n"),
        ["M1005 4:1-4:7"]
    );
    assert_eq!(problems("  X = 1\n"), ["M1005 1:1-1:3"]);
}

#[test]
fn a_block_is_not_empty() {
    assert_eq!(problems("fn a():\nfn b():\n    pass\n"), ["M1006 1:7-1:8"]);
    assert_eq!(problems("fn a():\n    # only this\n"), ["M1006 1:7-1:8"]);
    assert_eq!(problems("fn a():"), ["M1006 1:7-1:8"]);
    assert_eq!(
        problems("record R:\nenum E:\nX = 1\n"),
        ["M1006 1:9-1:10", "M1006 2:7-2:8"]
    );
    let parsed = parsed("fn a():\n");
    assert!(parsed.diagnostics[0].help[0].contains("pass"));
    assert_eq!(problems("fn a(): pass\n"), ["M1012 1:9-1:13"]);
}

#[test]
fn a_bracket_that_is_not_closed_costs_one_message() {
    assert_eq!(
        problems_inside("x = f(1, 2\ny = 3\nz = 4"),
        ["M1011 2:10-2:11"]
    );
    let tree = format!(
        "{:?}",
        parsed("fn a():\n    x = f(1,\n    y = 3\nX = 1\n").tree
    );
    assert!(tree.contains("(Assignment y = 3)"), "{tree}");
    assert!(tree.contains("(Constant X = 1)"), "{tree}");
    assert_eq!(problems_inside("x = [f(1]"), ["M1011 2:11-2:12"]);
    assert_eq!(problems_inside("x = f((1\ny = 2"), ["M1011 2:10-2:11"]);
    assert_eq!(
        problems_inside("x = f(1]\ny = 2"),
        ["M1011 2:12-2:13; opened here 2:10"]
    );
    assert_eq!(problems_inside("x = 1)\ny = 2"), ["M1011 2:10-2:11"]);
}

#[test]
fn block_comments_nest() {
    assert_eq!(outline("#[ a #[ b ]# c ]# X = 1\n"), "(Constant X = 1)");
    assert_eq!(outline("X = #[ ' ]# 1 # #[\n"), "(Constant X = 1)");
    assert_eq!(problems("X = 1\n#[ a #[ b ]#\nY = 2\n"), ["M1009 2:1-2:3"]);
    // It does not hide the lines before it, and nothing after it is guessed.
    assert_eq!(
        problems_inside("x = (1\n#[ a"),
        ["M1011 2:9-2:10", "M1009 3:5-3:7"]
    );
}

#[test]
fn a_comment_before_code_does_not_change_its_indentation() {
    assert_eq!(
        outline("fn a():\n    #[ x ]# pass\n    pass\n"),
        "(Function fn a (Parameters ( )) (Suite : (Pass pass) (Pass pass)))"
    );
}

#[test]
fn documentation_ends_at_the_end_of_a_line() {
    let long = "$[\nThe range $[0, 1]$ and a # sign, #[ too.\nEnd: x]$\n  ]$";
    for doc in [
        "$[ Math $[0, 1]$ inside ]$",
        long,
        "$[ a ]$ b\n]$",
        "$[ $[ a ]$",
    ] {
        assert_eq!(
            outline(&format!("{doc}\nX = 1\n")),
            format!("(Constant {doc} X = 1)")
        );
    }
    assert_eq!(outline("$[ a ]$   \r\nX = 1\n"), "(Constant $[ a ]$ X = 1)");
    assert_eq!(problems("$[ a ]\nX = 1\n"), ["M1009 1:1-1:3"]);
    assert_eq!(problems("$[ a]$\nX = 1\n"), ["M1009 1:1-1:3"]);
}

#[test]
fn an_empty_line_detaches_documentation() {
    let text = "$[ a ]$\n\nX = 1\n";
    let found = parsed(text).diagnostics;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, "M1014");
    assert_eq!(found[0].severity, Severity::Warning);
    assert_eq!(problems(text), ["M1014 1:1-1:8"]);
    assert_eq!(problems("X = 1\n$[ a ]$\n"), ["M1014 2:1-2:8"]);
    // A comment between them does not.
    assert_eq!(outline("$[ a ]$\n# b\nX = 1\n"), "(Constant $[ a ]$ X = 1)");
}
