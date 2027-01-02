//! M27.1.1: a literal is judged only when nothing can change its type any more.
//! @spec FR-3, FR-4, NFR-2
mod every;
mod findings;
mod open_uses;
mod semantics;
mod support;
use every::{Cases, answer, at_line};
use findings::report;
use open_uses::{ITEMS, USES, program};
use report::Source;
use semantics::FILE;

/// Code, line, column and words of each message.
type Said = (&'static str, usize, usize, String);

fn said(source: &str) -> Vec<Said> {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    let mut said: Vec<_> = found
        .messages
        .into_iter()
        .map(|(code, range, words)| {
            let (line, column) = at_line(source, range.start);
            (code, line, column, words)
        })
        .collect();
    said.sort();
    said
}

/// Line, kind and type of each operation.
fn recorded(text: &str) -> Vec<(usize, &'static str, Option<String>)> {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    let mut found: Vec<_> = check::check(&source, &parsed)
        .operations()
        .into_iter()
        .map(|o| (at_line(text, o.range.start as usize).0, o.kind, o.ty))
        .collect();
    found.sort();
    found
}

// Right programs.

const RIGHT_HEAD: &str = "fn gf(a: list[float]):\n    pass\n";

/// The lines between `x = []` and the line that shows the item type.
fn right(first: &str, lines: &str) -> String {
    let mut source = format!("{RIGHT_HEAD}fn f(c: bool):\n    {first}\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source.push_str("    x.append(1.5)\n");
    source
}

fn passes_like_the_written_form(forms: &[&str]) {
    let mut cases = Cases::default();
    for lines in forms {
        let open = right("x = []", lines);
        let written = right("x: list[float] = []", lines);
        cases.case(&open, || {
            assert_eq!(said(&written), [], "the written form:\n{written}");
            assert_eq!(said(&open), []);
            assert_eq!(recorded(&open), recorded(&written), "{written}");
        });
    }
    cases.finish();
}

#[test]
fn a_literal_goes_where_its_written_form_goes() {
    passes_like_the_written_form(&[
        "v = [1, x[0]]\ngf(v)",
        "v = [1, x[0]]\nk: list[float] = v",
        "v = [1, x[0]]\nfor q in v:\n    k: float = q",
        "v = [1, x[0]]\nk: float = v[0]",
        "v = [1, x[0]]\n_ = 1 in v",
        "_ = [1, x[0]] if c else [1.5]",
        "v = [1, x[0]]\n_ = [v, [1.5]]",
    ]);
}

#[test]
fn a_set_and_a_dictionary_pass() {
    passes_like_the_written_form(&[
        "v = {1, x[0]}\n_ = 1 in v",
        "v = {1, x[0]}\nk: set[float] = v",
        "v = {1: x[0], 1.5: x[0]}\n_ = 1 in v",
        "v = {1: x[0], 1.5: x[0]}\nk: dict[float, float] = v",
    ]);
}

#[test]
fn a_literal_inside_a_tuple_a_list_or_a_dictionary_passes() {
    passes_like_the_written_form(&[
        "v = ([1, x[0]], 2)\nk: tuple[list[float], int] = v",
        "v = [[1, x[0]]]\nk: list[list[float]] = v",
        "v = {1: [1, x[0]]}\nk: dict[int, list[float]] = v",
    ]);
}

// Wrong items.

/// The nine literals of the criterion, and the type of each with `§` for the item.
const LITERALS: [(&str, &str); 9] = [
    ("[1, x[0]]", "list[§]"),
    ("[x[0], 1]", "list[§]"),
    ("{1, x[0]}", "set[§]"),
    ("{1: x[0], 2: 3}", "dict[int, §]"),
    ("([1, x[0]], 1)", "tuple[list[§], int]"),
    ("[x[0] + 1]", "list[§]"),
    ("(x[0] + 1, 1)", "tuple[§, int]"),
    ("[[1, x[0]]]", "list[list[§]]"),
    ("{1: [2, x[0]]}", "dict[int, list[§]]"),
];

/// The uses that the findings named.
const NAMED_USES: [&str; 20] = [
    "k: str = v",
    "k: int = v",
    "_ = v.nope",
    "_ = u8(v)",
    "_ = v + 1",
    "_ = gi(v)",
    "_ = v()",
    "_ = v[\"a\"]",
    "if v:\n    pass",
    "for i in v[0]:\n    pass",
    "_ = -v",
    "_ = v if c else 1",
    "v = 1.5\n_ = v",
    "_ = len(v)",
    "_ = (v, 1)",
    "k: str = [v]",
    "_ = sum(v)",
    "v.append(d)",
    "k: str = v[0]",
    "a, b = v[0]",
];

/// Whether the use is refused whatever the type of the items is.
fn refused_for_every_item(ty: &str, lines: &str) -> bool {
    ITEMS.iter().all(|item| {
        let source = program("", (lines, ""), "").replacen(
            "fn f(",
            &format!("fn f(v: {}, ", ty.replace('§', item)),
            1,
        );
        !answer(&source).messages.is_empty()
    })
}

/// The literal of the list `x`, with `x` under a name that no use has.
fn literal(value: &str) -> String {
    value.replace("x[0]", "w[0]")
}

/// A wrong item gives the message of the written form at the literal, and nothing later.
/// A use that no item type makes right may have its own message.
fn one_message_for(value: &str, ty: &str, uses: &[&str]) {
    let value = literal(value);
    let mut cases = Cases::default();
    for lines in uses {
        let build = |first: &str| {
            program(
                &format!("{first}\nv = {value}"),
                (lines, ""),
                "w.append(\"a\")",
            )
        };
        let open = build("w = []");
        let written = build("w: list[str] = []");
        cases.case(&open, || {
            let at = at_line(&open, open.find("\n    v = ").unwrap() + 1).0;
            let on_literal = |all: &[Said]| {
                all.iter()
                    .filter(|one| one.1 == at)
                    .cloned()
                    .collect::<Vec<_>>()
            };
            let expected = said(&written);
            assert_eq!(on_literal(&expected).len(), 1, "{expected:?}\n{written}");
            let found = said(&open);
            assert_eq!(on_literal(&found), on_literal(&expected), "{found:?}");
            let last = open.trim_end().lines().count();
            for other in found.iter().filter(|one| one.1 != at) {
                assert!(
                    other.1 > at && other.1 < last && refused_for_every_item(ty, lines),
                    "a message about a later use: {found:?}\nwritten: {expected:?}"
                );
            }
        });
    }
    cases.finish();
}

fn findings_uses(from: usize, to: usize) {
    for (value, ty) in &LITERALS[from..to] {
        one_message_for(value, ty, &NAMED_USES);
    }
}

#[test]
fn a_wrong_item_of_a_list_or_a_set_gives_one_message() {
    findings_uses(0, 3);
}

#[test]
fn a_wrong_item_of_a_dictionary_or_a_tuple_gives_one_message() {
    findings_uses(3, 5);
}

#[test]
fn a_wrong_item_of_an_operation_gives_one_message() {
    findings_uses(5, 7);
}

#[test]
fn a_wrong_item_of_a_nested_literal_gives_one_message() {
    findings_uses(7, 9);
}

/// The uses of `open_uses` that stand in front of the line with the evidence.
fn all_uses() -> Vec<&'static str> {
    USES.iter()
        .filter(|(_, result)| result.is_empty())
        .map(|(lines, _)| *lines)
        .collect()
}

#[test]
fn no_use_of_a_wrong_list_speaks() {
    for (value, ty) in &LITERALS[..5] {
        one_message_for(value, ty, &all_uses());
    }
}

#[test]
fn no_use_of_a_wrong_operation_or_nested_literal_speaks() {
    for (value, ty) in &LITERALS[5..] {
        one_message_for(value, ty, &all_uses());
    }
}

/// Uses that read the value as a whole, so that none of them can tell the type of `x`.
const WHOLE_USES: [&str; 15] = [
    "pass",
    "_ = v",
    "_ = v.nope",
    "_ = v + 1",
    "_ = -v",
    "_ = u8(v)",
    "_ = v()",
    "_ = gi(v)",
    "k: str = v",
    "k: int = v",
    "k: str = [v]",
    "_ = (v, 1)",
    "_ = len(v)",
    "if v:\n    pass",
    "_ = v if c else 1",
];

#[test]
fn without_evidence_the_list_is_reported_alone() {
    let mut cases = Cases::default();
    for (value, ty) in LITERALS {
        let value = literal(value);
        for lines in WHOLE_USES {
            let open = program(&format!("w = []\nv = {value}"), (lines, ""), "");
            cases.case(&open, || {
                let at = at_line(&open, open.find("\n    w = ").unwrap() + 1).0;
                let found = said(&open);
                let first: Vec<_> = found.iter().filter(|one| one.1 <= at + 1).collect();
                assert!(
                    first.len() == 1
                        && first[0].0 == "M2007"
                        && first[0].1 == at
                        && first[0].2 == 5,
                    "{found:?}"
                );
                if found.len() > 1 {
                    assert!(refused_for_every_item(ty, lines), "{found:?}");
                }
            });
        }
    }
    cases.finish();
}

#[test]
fn a_wrong_argument_does_not_hide_what_follows() {
    let mut cases = Cases::default();
    for (item, ty) in [("1", "int"), ("1.5", "float")] {
        let build = |first: &str| {
            program(
                &format!("{first}\nv = [1, w[0]]"),
                ("v.append(missing)\nk: str = v", ""),
                &format!("w.append({item})"),
            )
        };
        let open = build("w = []");
        let written = build(&format!("w: list[{ty}] = []"));
        cases.case(&open, || {
            let expected = said(&written);
            let codes: Vec<_> = expected.iter().map(|one| one.0).collect();
            assert_eq!(codes, ["M2002", "M2030"], "{written}");
            assert_eq!(said(&open), expected);
        });
    }
    cases.finish();
}

#[test]
fn the_text_and_the_json_name_the_places_of_the_written_form() {
    let build = |first: &str| {
        format!("fn f():\n    {first}\n    v = [1, x[0]]\n    k: str = v\n    x.append(\"a\")\n")
    };
    let written = report(&build("x: list[str] = []"), 1);
    let open = report(&build("x = []"), 1);
    assert_eq!(open[0].code(), "M2008", "{}", open[0].words());
    assert_eq!(open[0].code(), written[0].code());
    assert_eq!(open[0].at, written[0].at);
    assert_eq!(open[0].related, written[0].related);
    assert_eq!(open[0].words(), written[0].words());
}
