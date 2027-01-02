//! M27.1.3: what reads the items of an open list settles it.
//! @spec FR-3, NFR-2
mod every;
mod occurrences;
mod semantics;
mod support;
use every::{Cases, answer, at_line, within};
use occurrences::types;
use report::Source;
use semantics::{Example, FILE, accepts};

/// A list, its type, and the lines that give its item type through each reader.
struct Value {
    literal: &'static str,
    ty: &'static str,
    /// Evidence at the item `a` of `for a in x:`.
    item: &'static [&'static str],
    /// Evidence at `y`, a list with the items of `x`. `§` is the item.
    y: &'static str,
    /// The same at `x`.
    x: &'static str,
}

const VALUES: [Value; 4] = [
    Value {
        literal: "[]",
        ty: "list[int]",
        item: &["k: int = a", "_ = gi(a)"],
        y: "y.append(§)",
        x: "x.append(§)",
    },
    Value {
        literal: "[[]]",
        ty: "list[list[int]]",
        item: &["a.append(1)"],
        y: "y[0].append(§)",
        x: "x[0].append(§)",
    },
    Value {
        literal: "[([], 1)]",
        ty: "list[tuple[list[int], int]]",
        item: &["a[0].append(1)"],
        y: "y[0][0].append(§)",
        x: "x[0][0].append(§)",
    },
    Value {
        literal: "[{1: []}]",
        ty: "list[dict[int, list[int]]]",
        item: &["a[1].append(1)"],
        y: "y[0][1].append(§)",
        x: "x[0][1].append(§)",
    },
];

impl Value {
    /// Evidence at `y`. A slice takes no new item, so the number of `[]` is read there.
    fn at_copy(&self, copy: &str) -> &'static str {
        if self.literal == "[]" && copy == COPIES[0] {
            "_ = gi(y[0])"
        } else {
            self.y
        }
    }
}

/// The ways to get the items of `x` as `y`.
const COPIES: [&str; 3] = ["y = x[0 to 1]", "y = x.copy()", "y = [a for a in x]"];

const HEAD: &str = "fn gi(a: int) -> int = a\n";

fn function(lines: &[&str]) -> String {
    let mut source = format!("{HEAD}fn f(c: bool):\n");
    for line in lines {
        for line in line.lines() {
            source.push_str(&format!("    {line}\n"));
        }
    }
    source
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

fn clean(source: &str) {
    let found = answer(source);
    assert!(
        found.messages.is_empty(),
        "{:?} in\n{source}",
        found.messages
    );
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
}

/// The program passes, and `x` and every operation have the types of the written form.
fn passes(ty: &str, literal: &str, rest: &[&str]) {
    let build = |first: String, last: Option<&str>| {
        let mut lines = vec![first.as_str()];
        lines.extend(rest);
        lines.extend(last);
        function(&lines)
    };
    let open = |last| build(format!("x = {literal}"), last);
    let written = |last| build(format!("x: {ty} = {literal}"), last);
    clean(&written(None));
    clean(&open(None));
    assert_eq!(recorded(&open(None)), recorded(&written(None)));
    // A line that refuses `x` names its type.
    let refused = |source: String| {
        answer(&source)
            .messages
            .into_iter()
            .map(|(code, range, words)| (code, at_line(&source, range.start), words))
            .collect::<Vec<_>>()
    };
    let expected = refused(written(Some("k: str = x")));
    assert_eq!(expected.len(), 1, "{expected:?}");
    assert_eq!(refused(open(Some("k: str = x"))), expected);
}

#[test]
fn an_item_read_by_a_loop_settles_the_list() {
    let mut cases = Cases::default();
    for value in &VALUES {
        for item in value.item {
            let lines = format!("for a in x:\n    {item}");
            cases.case(format!("{}; {item}", value.literal), || {
                passes(value.ty, value.literal, &[&lines]);
            });
        }
    }
    cases.finish();
}

fn through_a_copy(copy: &str) {
    let mut cases = Cases::default();
    for value in &VALUES {
        let evidence = value.at_copy(copy).replace('§', "1");
        cases.case(format!("{}; {copy}; {evidence}", value.literal), || {
            passes(value.ty, value.literal, &[copy, &evidence]);
        });
    }
    cases.finish();
}

#[test]
fn an_item_of_a_slice_settles_the_list() {
    through_a_copy(COPIES[0]);
}

#[test]
fn an_item_of_a_copy_settles_the_list() {
    through_a_copy(COPIES[1]);
}

#[test]
fn an_item_of_a_comprehension_settles_the_list() {
    through_a_copy(COPIES[2]);
}

#[test]
fn rows_take_their_type_from_a_loop() {
    let source = "fn f():\n    rows = [[]]\n    for r in rows:\n        r.append(1)\n";
    accepts(source);
    types(
        "fn f():\n    «rows» = [[]]\n    for r in rows:\n        r.append(1)\n    _ = «rows»\n",
        &["list[list[i64]]", "list[list[i64]]"],
    );
}

/// One M2008 at the marked item, related to the line of the first evidence.
fn clashes(first: &str, source: &str) {
    let value = within(source, &["M2008"]);
    let example = Example::new(source);
    let first = at_line(&example.source, example.source.find(first).unwrap()).0;
    let related: Vec<_> = value["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| place["span"]["start"]["line"].as_u64().unwrap() as usize)
        .collect();
    assert!(related.contains(&first), "{value}");
}

#[test]
fn evidence_that_does_not_fit_names_the_first_one() {
    let mut cases = Cases::default();
    let wrong = "«\"a\"»";
    for value in &VALUES {
        for copy in COPIES {
            // A number that is read from a slice takes no other type at a later line.
            if value.at_copy(copy) != value.y {
                continue;
            }
            for (first, second) in [
                (value.y.replace('§', "1"), value.x.replace('§', wrong)),
                (value.x.replace('§', "1"), value.y.replace('§', wrong)),
            ] {
                let source = function(&[&format!("x = {}", value.literal), copy, &first, &second]);
                cases.case(&source, || clashes(&first, &source));
            }
        }
        // The items of `[]` are plain numbers, so the loop gives them no second form.
        if value.literal == "[]" {
            continue;
        }
        let item = value.item[0].replace("(1)", &format!("({wrong})"));
        let first = value.x.replace('§', "1");
        let source = function(&[
            &format!("x = {}", value.literal),
            &first,
            &format!("for a in x:\n    {item}"),
        ]);
        cases.case(&source, || clashes(&first, &source));
        let first = value.item[0];
        let source = function(&[
            &format!("x = {}", value.literal),
            &format!("for a in x:\n    {first}"),
            &value.x.replace('§', wrong),
        ]);
        cases.case(&source, || clashes(first, &source));
    }
    cases.finish();
}

// Two open lists that meet before one gets its item.

/// Type, value and the way from `x` to the empty list.
const SHAPES: [(&str, &str, &str); 9] = [
    ("list[tuple[list[int], int]]", "[([], 1)]", "[0][0]"),
    ("list[dict[int, list[int]]]", "[{1: []}]", "[0][1]"),
    (
        "dict[int, list[tuple[list[int], int]]]",
        "{1: [([], 1)]}",
        "[1][0][0]",
    ),
    (
        "tuple[list[tuple[list[int], int]], int]",
        "([([], 1)], 1)",
        "[0][0][0]",
    ),
    (
        "list[list[tuple[list[int], int]]]",
        "[[([], 1)]]",
        "[0][0][0]",
    ),
    (
        "list[tuple[list[int], int]]",
        "[([], 1), ([], 2)]",
        "[1][0]",
    ),
    (
        "list[tuple[list[int], int]]",
        "[([], i) for i in d]",
        "[0][0]",
    ),
    ("dict[int, list[int]]", "{i: [] for i in d}", "[1]"),
    (
        "list[tuple[list[int], int]]",
        "[([], 1) if c else ([], 2)]",
        "[0][0]",
    ),
];

#[test]
fn two_open_lists_that_meet_settle_together() {
    let mut cases = Cases::default();
    for (ty, value, path) in SHAPES {
        for (meet, place) in [
            ("x = L".to_owned(), format!("x{path}")),
            ("y = x".to_owned(), format!("y{path}")),
            ("z = x if c else L".to_owned(), format!("z{path}")),
            ("z = [x, L]".to_owned(), format!("z[0]{path}")),
        ] {
            let meet = meet.replace('L', value);
            let evidence = format!("{place}.append(1)");
            let build = |first: String, last: &str| {
                format!(
                    "fn f(c: bool, d: list[int]):\n    {first}\n    {meet}\n    {evidence}\n{last}"
                )
            };
            let open = format!("x = {value}");
            let written = format!("x: {ty} = {value}");
            cases.case(build(open.clone(), ""), || {
                clean(&build(written.clone(), ""));
                clean(&build(open.clone(), ""));
                let refused = |first: &str| {
                    let source = build(first.to_owned(), "    k: str = x\n");
                    answer(&source)
                        .messages
                        .into_iter()
                        .map(|(code, range, words)| (code, at_line(&source, range.start), words))
                        .collect::<Vec<_>>()
                };
                let expected = refused(&written);
                assert_eq!(expected.len(), 1, "{expected:?}");
                assert_eq!(refused(&open), expected);
            });
        }
    }
    cases.finish();
}

#[test]
fn a_filter_or_a_calculated_item_gives_no_evidence_back() {
    let mut cases = Cases::default();
    for made in ["y = [a for a in x if c]", "y = [a * 2 for a in x]"] {
        let source = function(&["x = []", made, "y.append(1)"]);
        cases.case(&source, || {
            let found = answer(&source);
            assert_eq!(found.codes(), ["M2007"], "{:?}", found.messages);
            assert_eq!(&source[found.messages[0].1.clone()], "x");
        });
    }
    cases.finish();
}
