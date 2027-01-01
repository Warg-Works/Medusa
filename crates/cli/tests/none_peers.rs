//! M26.14.2: `None` beside an item that settles later is left to matching and options.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, function};

const PARAMS: &str = "c: bool, n: int";

/// A place where `P` and `Q` stand beside each other.
const PLACES: [&str; 9] = [
    "z = [P, Q]",
    "z = {P, Q}",
    "z = {1: P, 2: Q}",
    "z = P if c else Q",
    "z = match n:\n    case 0 => P\n    case _ => Q",
    "z = loop:\n    if c:\n        break P\n    break Q",
    "z = min(P, Q)",
    "z = max(P, Q)",
    "z = [P, P, Q]",
];

/// The listed places, by text and module, but those of the declarations of `x` and `y`.
fn places(source: &str) -> Vec<(usize, String, &'static str)> {
    let found = answer(source);
    assert!(
        found.messages.is_empty(),
        "{:?} in\n{source}",
        found.messages
    );
    found
        .undecided
        .iter()
        .map(|(range, module)| {
            (
                every::at_line(source, range.start).0,
                source[range.clone()].to_owned(),
                *module,
            )
        })
        .filter(|(line, ..)| *line > 2 + 1)
        .collect()
}

/// The program with open lists, and with their types written down.
fn forms(declare: &str, written: &str, line: &str, evidence: &str) -> (String, String) {
    let program = |first: &str| function(PARAMS, &format!("{first}\n{line}\n{evidence}"));
    (program(declare), program(written))
}

#[test]
fn none_beside_an_item_of_an_open_list_gets_no_message() {
    let mut cases = Cases::default();
    for place in PLACES {
        for (p, q) in [("x[0]", "None"), ("None", "x[0]")] {
            let line = place.replace('P', p).replace('Q', q);
            let (open, written) = forms(
                "x = []\npass",
                "x: list[int] = []\npass",
                &line,
                "x.append(1)",
            );
            cases.case(&line, || {
                assert_eq!(places(&open), places(&written), "{open}");
                assert!(
                    answer(&open).modules().contains("M6"),
                    "{:?}",
                    answer(&open).undecided
                );
            });
        }
    }
    cases.finish();
}

#[test]
fn two_open_items_beside_none() {
    let mut cases = Cases::default();
    for line in [
        "z = [x[0], y[0], None]",
        "z = [None, x[0], y[0]]",
        "z = [x[0], None, y[0]]",
        "z = {1: x[0], 2: None, 3: y[0]}",
        "z = min(x[0], None)\nw = min(None, y[0])",
    ] {
        let (open, written) = forms(
            "x = []\ny = []",
            "x: list[int] = []\ny: list[int] = []",
            line,
            "x.append(1)\ny.append(2)",
        );
        cases.case(line, || {
            assert_eq!(places(&open), places(&written), "{open}");
        });
    }
    cases.finish();
}

#[test]
fn the_evidence_before_the_place_gives_the_same() {
    let mut cases = Cases::default();
    for line in ["z = [x[0], None]", "z = [None, x[0]]"] {
        let source = function(PARAMS, &format!("x = []\nx.append(1)\n{line}"));
        cases.case(line, || {
            let found = answer(&source);
            assert!(found.messages.is_empty(), "{:?}", found.messages);
            assert!(found.modules().contains("M6"), "{:?}", found.undecided);
        });
    }
    cases.finish();
}
