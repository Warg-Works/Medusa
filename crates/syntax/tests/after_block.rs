//! What stands right behind a block at the level of the file gets the empty line of the block,
//! also a comment at the end of the file and detached documentation (1.N3).
//! @spec FR-1

mod formatting;
mod support;

use formatting::formatted;

const BLOCKS: [&str; 3] = [
    "fn f():\n    pass\n",
    "record R:\n    a: int\n",
    "fn f():\n    if a:\n        pass\n",
];

/// Formats a block with `behind` right after it, which has to get one empty line in between.
fn gets_its_empty_line(behind: &str) {
    for block in BLOCKS {
        let expected = format!("{block}\n{behind}");
        assert_eq!(formatted(&format!("{block}{behind}")), expected);
        assert_eq!(formatted(&expected), expected);
    }
}

#[test]
fn a_comment_at_the_end_of_the_file() {
    for comment in [
        "# a\n",
        "#[ a ]#\n",
        "# a\n# b\n",
        "#[ a ]#\n# b\n",
        "# a\n\n# b\n",
        "#[ a\n  b ]#\n",
    ] {
        gets_its_empty_line(comment);
    }
}

#[test]
fn detached_documentation() {
    for behind in [
        "$[ a ]$\n",
        "$[\n  a\n]$\n",
        "$[ a ]$\n\nX = 1\n",
        "$[ a ]$\n\nfn g():\n    pass\n",
        "$[ a ]$\n\n# b\n",
        "$[ a ]$\n# b\n",
    ] {
        gets_its_empty_line(behind);
    }
}

#[test]
fn two_detached_documentations_stay_together() {
    for behind in [
        "$[ a ]$\n$[ b ]$\n",
        "$[ a ]$\n$[ b ]$\n\nX = 1\n",
        // The second one belongs to the constant.
        "$[ a ]$\n$[ b ]$\nX = 1\n",
        "$[ a ]$\n\n$[ b ]$\n",
    ] {
        gets_its_empty_line(behind);
    }
    let text = "X = 1\n$[ a ]$\n$[ b ]$\n";
    assert_eq!(formatted(text), text);
}

#[test]
fn a_comment_as_deep_as_the_block_belongs_to_it() {
    for block in BLOCKS {
        for comment in ["    # a\n", "    #[ a ]#\n"] {
            let text = format!("{block}{comment}");
            assert_eq!(formatted(&text), text);
        }
        assert_eq!(
            formatted(&format!("{block}    # a\n# b\n")),
            format!("{block}    # a\n\n# b\n")
        );
    }
}

#[test]
fn what_has_no_block_gets_no_empty_line() {
    for text in [
        "X = 1\n# a\n",
        "X = 1\n#[ a ]#\n",
        "fn f() -> int = 1\n# a\n",
        "X = f(\n    a,  # x\n)\n# b\n",
    ] {
        assert_eq!(formatted(text), text);
    }
}
