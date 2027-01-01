//! M26.14.5: an annotation is suggested only where it repairs the line.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, within, words};

const PARAMS: &str = "c: bool, n: int, d: list[int]";

/// A line where no list can stand, with the code of the message and the part that is named.
const NO_LIST: [(&str, &str); 13] = [
    ("_ = «1 + []»", "M2014"),
    ("_ = «[] + 1»", "M2014"),
    ("_ = «-[]»", "M2014"),
    ("_ = «not []»", "M2014"),
    ("_ = «[] == 1»", "M2014"),
    ("_ = «[] ?? 1»", "M2014"),
    ("_ = «[] + []»", "M2014"),
    ("_ = «[] < []»", "M2014"),
    ("x = []\n«x += [1]»", "M2014"),
    ("x = []\n_ = «x < 1»", "M2014"),
    ("x = []\nif «x»:\n    pass", "M2032"),
    ("while «[]»:\n    pass", "M2032"),
    ("_ = «[]()»", "M2021"),
];

/// The same line with each empty list given the annotation that the help proposes.
fn annotated(lines: &str) -> String {
    let plain = lines.replace(['«', '»'], "");
    let mut out = String::new();
    let (first, rest) = match plain.split_once('\n') {
        Some(("x = []", rest)) => (String::from("x: list[int] = []"), rest.to_owned()),
        _ => (String::new(), plain.clone()),
    };
    if first.is_empty() {
        out.push_str("y: list[int] = []\n");
        out.push_str(&rest.replace("[]", "y"));
    } else {
        out.push_str(&first);
        out.push('\n');
        out.push_str(&rest);
    }
    out
}

#[test]
fn the_message_is_the_one_of_the_annotated_line() {
    let mut cases = Cases::default();
    for (marked, code) in NO_LIST {
        let source = function(PARAMS, marked);
        cases.case(marked, || {
            let value = within(&source, &[code]);
            let said = words(&value);
            assert!(!said.contains("annotation"), "{said}");
            let typed = function(PARAMS, &annotated(marked));
            let typed = answer(&typed);
            assert_eq!(
                typed.codes(),
                [code],
                "the annotated line: {:?}",
                typed.messages
            );
        });
    }
    cases.finish();
}

#[test]
fn a_member_that_no_list_has_and_a_panic_without_text() {
    let mut cases = Cases::default();
    for (marked, code) in [("_ = [].«nope»", "M2009"), ("panic(«[]»)", "M2025")] {
        let source = function(PARAMS, marked);
        cases.case(marked, || {
            let value = within(&source, &[code]);
            let said = words(&value);
            assert!(!said.contains("annotation"), "{said}");
        });
    }
    cases.finish();
}

#[test]
fn where_the_annotation_repairs_the_line_it_is_suggested() {
    let mut cases = Cases::default();
    for lines in [
        "_ = [] == []",
        "_ = 1 in []",
        "_ = [][0]",
        "for i in []:\n    pass",
        "_ = len([])",
    ] {
        let source = function(PARAMS, lines);
        cases.case(lines, || {
            let codes = answer(&source).codes();
            assert!(
                !codes.is_empty() && codes.iter().all(|code| *code == "M2007"),
                "{codes:?}"
            );
            let typed = function(
                PARAMS,
                &format!("y: list[int] = []\n{}", lines.replace("[]", "y")),
            );
            assert_eq!(answer(&typed).codes(), [""; 0], "{typed}");
        });
    }
    cases.finish();
}
