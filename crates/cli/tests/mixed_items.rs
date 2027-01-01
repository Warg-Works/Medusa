//! M26.17.4: a message that waits for a type is written, also when nothing settles the type.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, within};
use semantics::Example;

const HEAD: &str = "fn sink[T](v: T):\n    pass\n";
const PARAMS: &str = "c: bool, s: str";

/// A literal whose items do not agree: the text before the item that does not fit, that
/// item, the text after it, and the type that takes the first items.
const MIXED: [(&str, &str, &str, &str); 8] = [
    ("[[], ", "1", "]", "list[list[int]]"),
    ("[1, ", "[]", "]", "list[int]"),
    ("{1: [], 2: ", "1", "}", "dict[int, list[int]]"),
    ("{[], ", "1", "}", ""),
    ("[[1], ", "[[]]", "]", "list[list[int]]"),
    ("[[], ", "s", "]", "list[list[int]]"),
    ("[[], ", "(1, 2)", "]", "list[list[int]]"),
    ("[\"a\", ", "[]", "]", "list[str]"),
];

/// One M2008 inside the «mark».
fn clash(cases: &mut Cases, marked: String) {
    cases.case(&marked, || {
        let example = Example::new(&marked);
        let found = answer(&example.source);
        assert_eq!(found.codes(), ["M2008"], "{:?}", found.messages);
        within(&marked, &["M2008"]);
    });
}

fn each(lines: impl Fn(&str) -> String) {
    let mut cases = Cases::default();
    for (before, item, after, _) in MIXED {
        let literal = format!("{before}«{item}»{after}");
        clash(
            &mut cases,
            format!("{HEAD}{}", function(PARAMS, &lines(&literal))),
        );
    }
    cases.finish();
}

#[test]
fn as_a_value_and_inside_another_one() {
    for shape in [
        "_ = @",
        "x = @",
        "_ = (@, 1)",
        "_ = {1: @}",
        "_ = [@]",
        "sink(@)",
    ] {
        each(|literal| shape.replace('@', literal));
    }
}

#[test]
fn as_an_operand_a_condition_and_an_arm() {
    for shape in [
        "_ = @ == [1]",
        "_ = [1] == @",
        "_ = @ + [1]",
        "if @:\n    pass",
        "while @:\n    pass",
        "_ = not @",
        "_ = @ if c else [1]",
        "_ = [1] if c else @",
    ] {
        each(|literal| shape.replace('@', literal));
    }
}

#[test]
fn as_the_source_of_a_loop_and_before_a_member_or_an_index() {
    for shape in [
        "for i in @:\n    pass",
        "_ = [i for i in @]",
        "_ = @.nope",
        "_ = @[0]",
        "_ = @[0].nope",
        "@.append(1)",
        "_ = len(@)",
    ] {
        each(|literal| shape.replace('@', literal));
    }
}

#[test]
fn as_an_argument_and_a_result_of_a_declared_type() {
    let mut cases = Cases::default();
    for (before, item, after, ty) in MIXED {
        if ty.is_empty() {
            continue;
        }
        let literal = format!("{before}«{item}»{after}");
        for source in [
            format!("fn g(a: {ty}):\n    pass\nfn f({PARAMS}):\n    g({literal})\n"),
            format!("fn f({PARAMS}) -> {ty}:\n    return {literal}\n"),
            format!("fn f({PARAMS}):\n    x: {ty} = {literal}\n"),
        ] {
            clash(&mut cases, source);
        }
    }
    cases.finish();
}

#[test]
fn a_list_that_is_empty_at_first_gives_the_messages_of_the_written_form() {
    let mut cases = Cases::default();
    for (lines, codes) in [
        ("y = [x, 1]\nx.append(missing)", &["M2002", "M2008"][..]),
        ("y = [1, x]\nx.append(missing)", &["M2002", "M2008"]),
        ("y = {1: x, 2: 1}\nx.append(missing)", &["M2002", "M2008"]),
        ("y = {x, 1}\nx.append(missing)", &["M2002", "M2008"]),
        ("y = [x, s]\nx.append(missing)", &["M2002", "M2008"]),
        ("y = [x, (1, 2)]\nx.append(missing)", &["M2002", "M2008"]),
        ("y = [x, 1]\nx.append(1)", &["M2008"]),
        ("y = [x, 1]", &["M2008"]),
        ("y = [[x], [1]]\nx.append(missing)", &["M2002", "M2008"]),
        (
            "y = [x, 1]\nz = [x, \"a\"]\nx.append(1)",
            &["M2008", "M2008"],
        ),
        ("y = (x, [x, 1])\nx.append(missing)", &["M2002", "M2008"]),
    ] {
        let program = |first: &str| function(PARAMS, &format!("{first}\n{lines}"));
        let (open, written) = (program("x = []"), program("x: list[int] = []"));
        cases.case(&open, || {
            let sorted = |source: &str| {
                let mut found = answer(source).codes();
                found.sort();
                found
            };
            assert_eq!(sorted(&written), codes, "the written form");
            assert_eq!(sorted(&open), codes);
        });
    }
    cases.finish();
}

#[test]
fn items_that_agree_still_pass() {
    let mut cases = Cases::default();
    for lines in [
        "_ = [[], [1]]",
        "_ = [[1], []]",
        "_ = {1: [], 2: [1]}",
        "_ = [[], [[1]]]",
        "x = [[], [s]]\nk: list[list[str]] = x",
        "x: list[str] = []\ny = [x, []]",
        "x = []\ny = [x, [1]]\nx.append(2)",
        "_ = [(1, []), (2, [1])]",
    ] {
        let source = function(PARAMS, lines);
        cases.case(lines, || {
            let found = answer(&source);
            assert!(found.messages.is_empty(), "{:?}", found.messages);
        });
    }
    cases.finish();
}
