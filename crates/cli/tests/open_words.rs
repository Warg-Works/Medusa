//! M26.19.2: no message prints a part of a type that is known in the end.
//! @spec FR-3, NFR-2
mod every;
mod open_uses;
mod semantics;
mod support;
use every::{Cases, answer, at_line, within, words};
use open_uses::{USES, VALUES, Value, program};

/// Code, line and words of each message.
fn said(source: &str) -> Vec<(&'static str, usize, String)> {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    let mut said: Vec<_> = found
        .messages
        .into_iter()
        .map(|(code, range, words)| (code, at_line(source, range.start).0, words))
        .collect();
    said.sort();
    said
}

/// With the evidence of a later line, each word is that of the written type.
fn like_the_written_form(value: &Value) {
    let mut cases = Cases::default();
    for one in USES {
        if !one.1.is_empty() || matches!(one.0, "v.append()" | "_ = v[0][0]") {
            continue;
        }
        for (evidence, item) in value.evidence {
            let open = program(&format!("v = {}", value.literal), one, evidence);
            let ty = value.ty.replace('§', item);
            let written = program(&format!("v: {ty} = {}", value.literal), one, evidence);
            cases.case(&open, || {
                let expected = said(&written);
                if !expected.is_empty() {
                    assert_eq!(said(&open), expected, "{written}");
                }
            });
        }
    }
    cases.finish();
}

#[test]
fn a_refused_program_with_an_empty_list() {
    like_the_written_form(&VALUES[0]);
}

#[test]
fn a_refused_program_with_an_empty_list_inside_a_list() {
    like_the_written_form(&VALUES[1]);
}

#[test]
fn a_refused_program_with_a_tuple_or_a_dictionary() {
    like_the_written_form(&VALUES[2]);
    like_the_written_form(&VALUES[3]);
}

/// Each form gives messages with `@` where the empty list stands, whose words name the
/// item type that a later line shows.
const NAMED: [&str; 16] = [
    "n = 1\n@\nn = x",
    "n = 1\n@\nif c:\n    n = x",
    "n = 1\n@\nwhile c:\n    n = x",
    "n = 1\n@\nfor i in 0 to 3:\n    n = x",
    "@\n_ = x if c else 1",
    "@\n_ = 1 if c else x",
    "@\n_ = [x] + 1",
    "@\n_ = -[x]",
    "@\n_ = [x].nope",
    "@\n_ = [x]()",
    "@\ny = [x, 1]",
    "@\n_ = (x, 1) + 1",
    "@\n_ = {1: x} + 1",
    "@\n_ = {x: 1}.nope",
    "@\nk: str = [x if c else x]",
    "@\nk: str = x",
];

fn lines(source: &str) -> String {
    let mut out = String::from("fn f(c: bool):\n");
    for line in source.lines() {
        out.push_str(&format!("    {line}\n"));
    }
    out
}

#[test]
fn the_item_type_is_named() {
    let mut cases = Cases::default();
    for form in NAMED {
        for (item, value) in [("i64", "1"), ("str", "\"a\""), ("list[i64]", "[1]")] {
            let open = lines(&format!(
                "{}\nx.append({value})",
                form.replace('@', "x = []")
            ));
            let written = lines(&format!(
                "{}\nx.append({value})",
                form.replace('@', &format!("x: list[{item}] = []"))
            ));
            cases.case(&open, || {
                let expected = said(&written);
                assert!(!expected.is_empty(), "nothing is refused in\n{written}");
                let found = said(&open);
                assert_eq!(found, expected, "{written}");
                assert!(
                    !found.iter().any(|(.., words)| words.contains('?')),
                    "{found:?}"
                );
            });
        }
    }
    cases.finish();
}

#[test]
fn an_unknown_item_stays_a_question_mark() {
    let mut cases = Cases::default();
    for (marked, part) in [
        ("fn f():\n    x = []\n    _ = «-x»\n", "list[?]"),
        ("fn f():\n    x = []\n    _ = «x + 1»\n", "list[?]"),
        ("fn f():\n    x = []\n    _ = x.«nope»\n", "list[?]"),
        ("fn f():\n    x = []\n    _ = «-[x]»\n", "list[list[?]]"),
    ] {
        cases.case(marked, || {
            let code = if marked.contains("nope") {
                "M2009"
            } else {
                "M2014"
            };
            let said = words(&within(marked, &[code]));
            assert!(said.contains(part), "{said}");
        });
    }
    cases.finish();
}

#[test]
fn the_messages_stay_in_the_order_of_the_source() {
    let source = lines("x = []\n_ = -x\n_ = missing\n_ = x + 1\nx.append(1)");
    let found = answer(&source);
    let starts: Vec<_> = found
        .messages
        .iter()
        .map(|(_, range, _)| range.start)
        .collect();
    assert_eq!(found.codes(), ["M2014", "M2002", "M2014"], "{source}");
    assert!(starts.is_sorted(), "{:?}", found.messages);
}
