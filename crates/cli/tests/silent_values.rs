//! M27.4.4: no value stays open without a message (D-43, D-46).
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line};
use report::Source;
use semantics::FILE;

fn function(lines: &str) -> String {
    let mut source = "fn f(d: list[int], c: bool):\n".to_owned();
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The same lines with the type of the named list written at its first assignment.
fn written(lines: &str, name: &str, ty: &str) -> String {
    let start = format!("{name} = []");
    assert!(lines.contains(&start), "no empty {name}");
    lines.replacen(&start, &format!("{name}: {ty} = []"), 1)
}

/// Code, line, characters to the end of the line, which a written type in front does
/// not change, and words.
type Said = (&'static str, usize, usize, String);

fn said(source: &str) -> Vec<Said> {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    let mut said: Vec<_> = found
        .messages
        .into_iter()
        .map(|(code, range, words)| {
            let line = at_line(source, range.start).0;
            let rest = source[range.start..].split('\n').next().unwrap();
            (code, line, rest.chars().count(), words)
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

/// The program answers as its written form, with these codes.
fn like_the_written(cases: &mut Cases, lines: &str, name: &str, ty: &str, codes: &[&str]) {
    cases.case(lines.replace('\n', "; "), || {
        let open = function(lines);
        let full = function(&written(lines, name, ty));
        let given: Vec<_> = said(&full).into_iter().map(|one| one.0).collect();
        assert_eq!(given, codes, "the written form:\n{full}");
        assert_eq!(said(&open), said(&full), "written form:\n{full}");
        assert_eq!(recorded(&open), recorded(&full), "written form:\n{full}");
    });
}

// A length is a number, whatever the items are.

const LENGTHS: [&str; 6] = [
    "len(rows)",
    "len(rows[0 to 1])",
    "len(rows.copy())",
    "len({a for a in rows})",
    "len({a: 1 for a in rows})",
    "len([a for a in rows])",
];

const ROWS: &str = "list[tuple[int, int]]";

#[test]
fn a_new_row_can_hold_the_length_of_the_rows() {
    let mut cases = Cases::default();
    for length in LENGTHS {
        let lines = format!("rows = []\nfor q in d:\n    rows.append(({length}, q))");
        like_the_written(&mut cases, &lines, "rows", ROWS, &[]);
        let lines = format!("{lines}\nk: str = rows");
        like_the_written(&mut cases, &lines, "rows", ROWS, &["M2030"]);
    }
    cases.finish();
}

// Values that wait for themselves or for each other.

/// Lines in which the new item of a list reads the list. `§` is the list that takes the
/// item, and `x` the list that is read.
const CIRCLES: [&str; 6] = [
    "§.append([x[0]])",
    "for a in x:\n    §.append([a])",
    "§.append(x[0 to 1])",
    "§[0] = x[0 to 1]",
    "§.append((x, 1))",
    "§.append([a for a in x if c])",
];

/// Each circle alone, in a loop, and with the item put into a copy of the list.
fn circles() -> Vec<String> {
    let mut all = Vec::new();
    for circle in CIRCLES {
        let alone = circle.replace('§', "x");
        all.push(format!("x = []\n{alone}"));
        let inside: Vec<_> = alone.lines().map(|line| format!("    {line}")).collect();
        all.push(format!("x = []\nfor q in d:\n{}", inside.join("\n")));
        all.push(format!(
            "x = []\nz = x.copy()\n{}",
            circle.replace('§', "z")
        ));
    }
    all
}

/// Two or three lists that wait for each other. The first one is `x`.
const WAITING: [&str; 4] = [
    "x = []\ny = []\nx.append([y[0]])\ny.append([x[0]])",
    "x = []\ny = []\nx.append(y[0])\ny.append(x[0])",
    "x = []\ny = []\nz = []\nx.append([y[0]])\ny.append([z[0]])\nz.append([x[0]])",
    "x = []\ny = []\nz = []\nx.append(y[0])\ny.append(z[0])\nz.append(x[0])",
];

/// One M2007 at the name `x`, and nothing else.
fn asks_for_x(cases: &mut Cases, lines: &str) {
    cases.case(lines.replace('\n', "; "), || {
        let source = function(lines);
        let found = answer(&source);
        assert_eq!(found.codes(), ["M2007"], "{:?}", found.messages);
        let range = found.messages[0].1.clone();
        assert_eq!(at_line(&source, range.start), (2, 5), "{source}");
        assert_eq!(&source[range], "x");
        assert_eq!(found.messages[0].2, "Cannot infer the element type of x");
    });
}

#[test]
fn a_list_whose_item_reads_it_asks_for_its_type() {
    let mut cases = Cases::default();
    for lines in circles() {
        asks_for_x(&mut cases, &lines);
    }
    cases.finish();
}

#[test]
fn lists_that_wait_for_each_other_ask_once() {
    let mut cases = Cases::default();
    for lines in WAITING {
        asks_for_x(&mut cases, lines);
    }
    cases.finish();
}

#[test]
fn evidence_from_outside_the_circle_settles_all() {
    let mut cases = Cases::default();
    for (lines, types) in [
        (
            "x = []\ny = []\nx.append(y[0])\ny.append(x[0])\nx.append(1)",
            vec![("x", "list[int]"), ("y", "list[int]")],
        ),
        (
            "x = []\ny = []\nz = []\nx.append(y[0])\ny.append(z[0])\nz.append(x[0])\nz.append(\"a\")",
            vec![("x", "list[str]"), ("y", "list[str]"), ("z", "list[str]")],
        ),
        (
            "x = []\ny = []\nx.append([y[0]])\ny.append(x[0][0])\ny.append(1)",
            vec![("x", "list[list[int]]"), ("y", "list[int]")],
        ),
        (
            "x = []\nx.append(x[0])\nx.append(1)",
            vec![("x", "list[int]")],
        ),
    ] {
        cases.case(lines.replace('\n', "; "), || {
            let mut full = lines.to_owned();
            for (name, ty) in &types {
                full = written(&full, name, ty);
            }
            let (open, full) = (function(lines), function(&full));
            assert_eq!(said(&full), [], "the written form:\n{full}");
            assert_eq!(said(&open), said(&full), "written form:\n{full}");
            assert_eq!(recorded(&open), recorded(&full), "written form:\n{full}");
        });
    }
    cases.finish();
}

/// A later mistake behind a circle is never lost in silence.
fn not_silent(later: &str) {
    let mut cases = Cases::default();
    for lines in circles()
        .into_iter()
        .chain(WAITING.iter().map(|lines| (*lines).to_owned()))
    {
        let source = function(&format!("{lines}\n{later}"));
        cases.case(&source, || {
            assert!(!answer(&source).messages.is_empty(), "passes:\n{source}");
        });
    }
    cases.finish();
}

#[test]
fn a_wrong_assignment_behind_a_circle_is_not_silent() {
    not_silent("k: str = x");
}

#[test]
fn a_missing_member_behind_a_circle_is_not_silent() {
    not_silent("_ = x.nope");
}
