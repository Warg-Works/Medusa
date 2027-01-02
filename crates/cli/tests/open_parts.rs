//! M26.3.1: every use settles an empty list that is a part of another value.
//! @spec FR-3, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, function, left_to, within};
use findings::related;
use report::Source;
use semantics::FILE;
use std::process::Command;
use support::{Folder, medusa, text};

const PARAMS: &str = "c: bool, n: int, d: list[int]";

/// The types at the names of a program, by line, word and type.
fn types(source: &str) -> Vec<(usize, String, String)> {
    let parsed = Source::new(FILE, source);
    // These programs are about types: ownership has tests of its own.
    let checked = check::types(&parsed, &syntax::parse(&parsed));
    let mut found = Vec::new();
    let mut offset = 0;
    for (number, line) in source.split_inclusive('\n').enumerate() {
        let mut start = None;
        for (at, character) in line.char_indices() {
            let word = character.is_ascii_alphanumeric() || character == '_';
            match (word, start) {
                (true, None) => start = Some(at),
                (false, Some(from)) => {
                    if let Some(ty) = checked.type_at((offset + from) as u32) {
                        found.push((number, line[from..at].to_owned(), ty.to_owned()));
                    }
                    start = None;
                }
                _ => {}
            }
        }
        offset += line.len();
    }
    found
}

/// The program passes with the types that it has when the list is annotated.
fn like_annotated(open: &str, written: &str) {
    let (open, written) = (function(PARAMS, open), function(PARAMS, written));
    for source in [&written, &open] {
        let found = answer(source);
        assert_eq!(found.codes(), [""; 0], "{:?} in\n{source}", found.messages);
        assert!(found.undecided.is_empty(), "{:?}", found.undecided);
    }
    assert_eq!(types(&open), types(&written), "open form first:\n{open}");
}

#[test]
fn a_list_chosen_between_or_compared() {
    let mut cases = Cases::default();
    for (open, written) in [
        (
            "x = []\ny = x if c else []\nx.append(1)",
            "x: list[int] = []\ny = x if c else []\nx.append(1)",
        ),
        ("if d == []:\n    pass", "if d == []:\n    pass"),
        ("if [] == d:\n    pass", "if [] == d:\n    pass"),
        (
            "y = [] if c else []\ny.append(1)",
            "y: list[int] = [] if c else []\ny.append(1)",
        ),
        (
            "y = match n:\n    case 0 => []\n    case _ => []\ny.append(1)",
            "y: list[int] = match n:\n    case 0 => []\n    case _ => []\ny.append(1)",
        ),
        (
            "y = loop:\n    if c:\n        break []\n    break []\ny.append(1)",
            "y: list[int] = loop:\n    if c:\n        break []\n    break []\ny.append(1)",
        ),
    ] {
        cases.case(open, || like_annotated(open, written));
    }
    cases.finish();
}

#[test]
fn a_list_inside_a_tuple_a_dictionary_or_a_list() {
    let mut cases = Cases::default();
    for (open, written) in [
        (
            "x = ([], 1)\nx[0].append(1)",
            "x: tuple[list[int], int] = ([], 1)\nx[0].append(1)",
        ),
        (
            "x = ([], 1)\n(a, b) = x\na.append(1)",
            "x: tuple[list[int], int] = ([], 1)\n(a, b) = x\na.append(1)",
        ),
        (
            "x = []\nx.append(([], 1))\nx.append(([2], 1))",
            "x: list[tuple[list[int], int]] = []\nx.append(([], 1))\nx.append(([2], 1))",
        ),
        (
            "m = {\"a\": []}\nm[\"a\"].append(1)",
            "m: dict[str, list[int]] = {\"a\": []}\nm[\"a\"].append(1)",
        ),
        (
            "m = {\"a\": []}\nm[\"b\"] = [1]",
            "m: dict[str, list[int]] = {\"a\": []}\nm[\"b\"] = [1]",
        ),
        (
            "m = {1: [], 2: [1]}",
            "m: dict[int, list[int]] = {1: [], 2: [1]}",
        ),
        (
            "x = [[] for q in d]\nx[0].append(1)",
            "x: list[list[int]] = [[] for q in d]\nx[0].append(1)",
        ),
        (
            "x = [[] for q in d]\nx.append(d)",
            "x: list[list[int]] = [[] for q in d]\nx.append(d)",
        ),
    ] {
        cases.case(open, || like_annotated(open, written));
    }
    cases.finish();
}

#[test]
fn a_number_written_into_an_open_name_takes_the_type_that_settles() {
    let mut cases = Cases::default();
    for (first, evidence) in [
        ("k = x[0]\nk = 1", "x.append(1.5)"),
        ("k = x[0]\nk = 1", "x.append(u8(1))"),
        ("k = x[0]\nk = u8(1)", "x.append(u8(1))"),
        ("k = x[0]\nk = f32(1)", "x.append(f32(2))"),
        ("k = x[0] if c else 0", "x.append(1.5)"),
        ("k = x[0] if c else 0", "x.append(f32(1.5))"),
        ("k = 0 if c else x[0]", "x.append(f32(1.5))"),
    ] {
        let source = function(PARAMS, &format!("x = []\n{first}\n{evidence}"));
        cases.case(&source, || {
            let found = answer(&source);
            assert_eq!(found.codes(), [""; 0], "{:?}", found.messages);
        });
    }
    cases.finish();
}

#[test]
fn evidence_that_does_not_fit_names_the_first_evidence() {
    let mut cases = Cases::default();
    for (first, one, two) in [
        ("x = ([], 1)", "x[0].append(‹1›)", "x[0].append(«\"a\"»)"),
        (
            "x = []\ny = x if c else []",
            "x.append(‹1›)",
            "y.append(«\"a\"»)",
        ),
        (
            "m = {\"a\": []}",
            "m[\"a\"].append(‹1›)",
            "m[\"a\"].append(«\"a\"»)",
        ),
    ] {
        let source = function(PARAMS, &format!("{first}\n{one}\n{two}"));
        cases.case(&source, || {
            related(&source, "M2008");
        });
    }
    cases.finish();
}

#[test]
fn without_any_evidence_there_is_one_message() {
    let mut cases = Cases::default();
    for marked in [
        "«x» = []\n«y» = x if c else []",
        "«y» = [] if c else []",
        "«x» = []\nif c:\n    pass",
        "_ = («[]», 1)",
        "_ = {1: «[]»}",
        "_ = [«[]»]",
    ] {
        let source = function(PARAMS, marked);
        cases.case(marked, || {
            within(&source, &["M2007"]);
        });
    }
    // The name is `x`, and the empty list stands inside of its value.
    let source = function(PARAMS, "«x» = («[]», 1)");
    cases.case("x = ([], 1)", || {
        within(&source, &["M2007"]);
    });
    cases.finish();
}

#[test]
fn lists_that_are_compared_or_chosen_between_stay_two_values() {
    let mut cases = Cases::default();
    for (lines, count) in [
        ("y = [] if c else []\ny.append(1)", 2),
        ("if d == []:\n    pass", 1),
        ("x = []\ny = x if c else []\nx.append(1)", 2),
    ] {
        let source = function(PARAMS, lines);
        cases.case(lines, || {
            let parsed = Source::new(FILE, &source);
            let checked = check::types(&parsed, &syntax::parse(&parsed));
            assert!(checked.diagnostics.is_empty(), "{source}");
            let literals: Vec<_> = source.match_indices("[]").map(|(at, _)| at).collect();
            assert_eq!(literals.len(), count);
            let operations = checked.operations();
            for at in literals {
                let own = operations
                    .iter()
                    .find(|o| o.range.start as usize == at && o.range.end as usize == at + 2)
                    .unwrap_or_else(|| panic!("no operation for the list at {at}"));
                assert_eq!(own.ty.as_deref(), Some("list[i64]"), "{}", own.kind);
            }
        });
    }
    cases.finish();
}

#[test]
fn a_dictionary_of_open_lists_waits_for_nothing() {
    let mut cases = Cases::default();
    let source = function(PARAMS, "x = {1: []}\nx[2] = [1]");
    cases.case(&source, || {
        let found = answer(&source);
        assert_eq!(found.codes(), [""; 0], "{:?}", found.messages);
    });
    // What is still left to a later module stays listed.
    let source = format!(
        "fn id[T](x: T) -> T = x\n{}",
        function(PARAMS, "x = []\ny = x\ny.append(id(3))")
    );
    cases.case(&source, || left_to(&source, "M7"));
    // An option is a type like any other, and appending one is typed (M4.1.1).
    let source = function("o: int?", "x = []\ny = x\ny.append(o)");
    cases.case(&source, || {
        let found = answer(&source);
        assert_eq!(found.codes(), [""; 0], "{:?}", found.messages);
        assert!(found.undecided.is_empty(), "{:?}", found.undecided);
        let list = Some("list[i64?]".to_owned());
        let named = |name: &str| {
            let found = types(&source).into_iter().find(|(_, word, _)| word == name);
            found.map(|(.., ty)| ty)
        };
        assert_eq!((named("x"), named("y")), (list.clone(), list));
    });
    cases.finish();
}

/// Checks a long program in its own process, so that a deep walk cannot end the test.
fn finishes(source: &str) {
    let folder = Folder::new();
    std::fs::write(folder.path().join(FILE), source).unwrap();
    let output = Command::new("timeout")
        .arg("120")
        .arg(medusa())
        .args(["check", FILE])
        .current_dir(folder.path())
        .env("MEDUSA_TEST_STAGE", "types")
        .output()
        .unwrap();
    let start: String = text(&output.stderr).chars().take(400).collect();
    assert_eq!(output.status.code(), Some(0), "{start}");
}

#[test]
fn ten_thousand_nested_open_lists_finish() {
    let mut source = String::from("fn f():\n    x0 = []\n");
    for level in 1..=10_000 {
        source.push_str(&format!("    x{level} = [x{}]\n", level - 1));
    }
    source.push_str("    x0.append(1)\n");
    finishes(&source);
}

#[test]
fn ten_thousand_joined_open_lists_finish() {
    let mut source = String::from("fn f():\n");
    for name in 0..10_000 {
        source.push_str(&format!("    x{name} = []\n"));
    }
    source.push_str("    _ = [x0");
    for name in 1..10_000 {
        source.push_str(&format!(",\n         x{name}"));
    }
    source.push_str("]\n    x0.append(1)\n    n: int = x9999[0]\n");
    finishes(&source);
}
