//! M26.14.6: a message names the type that is known at the end.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function, within, words};

const HEAD: &str = "record R:\n    s: str\nfn g(a: str):\n    pass\n";
const PARAMS: &str = "c: bool, n: int, write r: R, write m: list[str]";

/// A line over the open list `x` that gets one message.
const LINES: [&str; 11] = [
    "y: str = x",
    "g(x)",
    "r.s = x",
    "m.append(x)",
    "m[0] = x",
    "_ = x + 1",
    "if x:\n    pass",
    "_ = x(1)",
    "_ = u8(x)",
    "_ = x.nope",
    "t = (x, 1)\ny: str = t",
];

/// The message of a program with one error, as its code and words.
fn only(source: &str) -> (&'static str, String) {
    let found = answer(source);
    assert_eq!(found.messages.len(), 1, "{:?} in\n{source}", found.messages);
    (found.messages[0].0, found.messages[0].2.clone())
}

#[test]
fn the_words_are_those_of_the_written_type() {
    let mut cases = Cases::default();
    for line in LINES {
        for (ty, evidence) in [("int", "1"), ("str", "\"a\"")] {
            let program = |first: &str| {
                format!(
                    "{HEAD}{}",
                    function(PARAMS, &format!("{first}\n{line}\nx.append({evidence})"))
                )
            };
            let (open, written) = (program("x = []"), program(&format!("x: list[{ty}] = []")));
            cases.case(format!("{line:?} with {ty}"), || {
                let expected = only(&written);
                assert_eq!(only(&open), expected, "{open}");
                assert!(!expected.1.contains('?'), "{expected:?}");
            });
        }
    }
    cases.finish();
}

#[test]
fn the_evidence_before_the_line_gives_the_same() {
    let mut cases = Cases::default();
    for line in LINES {
        let program = |first: &str| {
            format!(
                "{HEAD}{}",
                function(PARAMS, &format!("{first}\nx.append(1)\n{line}"))
            )
        };
        let (open, written) = (program("x = []"), program("x: list[int] = []"));
        cases.case(line, || {
            assert_eq!(only(&open), only(&written), "{open}");
        });
    }
    cases.finish();
}

#[test]
fn a_result_names_it_too() {
    let mut cases = Cases::default();
    for (ty, evidence, said) in [("i64", "1", "list[i64]"), ("str", "\"a\"", "list[str]")] {
        let source =
            format!("fn f() -> int:\n    x = []\n    «return x»\n    x.append({evidence})\n");
        cases.case(ty, || {
            let value = within(&source, &["M2026"]);
            let text = words(&value);
            assert!(text.contains(said), "{text}");
            assert!(!text.contains("list[?]"), "{text}");
        });
    }
    cases.finish();
}

#[test]
fn the_message_of_the_plan() {
    let source = "fn f():\n    x = []\n    y: int = x\n    x.append(1)\n";
    let found = only(source);
    assert_eq!(found.0, "M2030");
    assert_eq!(found.1, "Cannot assign list[i64] to y of type i64");
}

#[test]
fn without_evidence_the_open_part_stays_a_question_mark() {
    let source = "fn f():\n    x = []\n    y: int = x\n";
    let found = answer(source);
    let all: Vec<_> = found.messages.iter().map(|message| &message.2).collect();
    assert!(all.iter().any(|said| said.contains("list[?]")), "{all:?}");
}
