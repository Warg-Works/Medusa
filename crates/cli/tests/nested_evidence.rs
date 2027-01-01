//! M26.19.3: an empty list settles at every depth.
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, at_line, within, words};
use report::Source;
use semantics::{Example, FILE};

/// A value that holds an empty list somewhere inside.
struct Shape {
    ty: &'static str,
    value: &'static str,
    /// The empty list, from `x`.
    path: &'static str,
    /// The same value with a fitting item in it, before and after the empty list.
    beside: &'static [&'static str],
    /// Statements that give evidence by a whole part: an item added or written.
    parts: &'static [&'static str],
    /// A value of the type that shows the item type, for arguments and the like.
    fitting: &'static str,
}

const PAIRS: &str = "list[tuple[list[int], int]]";

const SHAPES: [Shape; 9] = [
    Shape {
        ty: PAIRS,
        value: "[([], 1)]",
        path: "x[0][0]",
        beside: &["[(d, 0), ([], 1)]", "[([], 1), (d, 0)]"],
        parts: &["x.append((d, 1))", "x[0] = (d, 1)"],
        fitting: "[(d, 1)]",
    },
    Shape {
        ty: "list[dict[int, list[int]]]",
        value: "[{1: []}]",
        path: "x[0][1]",
        beside: &["[{1: d}, {1: []}]", "[{1: []}, {1: d}]", "[{1: [], 2: d}]"],
        parts: &["x.append({1: d})", "x[0] = {1: d}", "x[0][2] = d"],
        fitting: "[{1: d}]",
    },
    Shape {
        ty: "dict[int, list[tuple[list[int], int]]]",
        value: "{1: [([], 1)]}",
        path: "x[1][0][0]",
        beside: &["{1: [(d, 0)], 2: [([], 1)]}", "{1: [([], 1), (d, 0)]}"],
        parts: &["x[1].append((d, 1))", "x[2] = [(d, 1)]", "x[1][0] = (d, 1)"],
        fitting: "{1: [(d, 1)]}",
    },
    Shape {
        ty: "tuple[list[tuple[list[int], int]], int]",
        value: "([([], 1)], 1)",
        path: "x[0][0][0]",
        beside: &["([(d, 0), ([], 1)], 1)", "([([], 1), (d, 0)], 1)"],
        parts: &["x[0].append((d, 1))", "x[0][0] = (d, 1)"],
        fitting: "([(d, 1)], 1)",
    },
    Shape {
        ty: "list[list[tuple[list[int], int]]]",
        value: "[[([], 1)]]",
        path: "x[0][0][0]",
        beside: &["[[(d, 0)], [([], 1)]]", "[[([], 1), (d, 0)]]"],
        parts: &[
            "x.append([(d, 1)])",
            "x[0].append((d, 1))",
            "x[0][0] = (d, 1)",
        ],
        fitting: "[[(d, 1)]]",
    },
    Shape {
        ty: PAIRS,
        value: "[([], 1), ([], 2)]",
        path: "x[1][0]",
        beside: &["[([], 1), ([], 2), (d, 3)]", "[(d, 0), ([], 1), ([], 2)]"],
        parts: &["x.append((d, 1))", "x[0] = (d, 1)"],
        fitting: "[(d, 1)]",
    },
    Shape {
        ty: PAIRS,
        value: "[([], i) for i in d]",
        path: "x[0][0]",
        beside: &[],
        parts: &["x.append((d, 1))", "x[0] = (d, 1)"],
        fitting: "[(d, 1)]",
    },
    Shape {
        ty: "dict[int, list[int]]",
        value: "{i: [] for i in d}",
        path: "x[1]",
        beside: &[],
        parts: &["x[1] = d", "x[2] = [1]"],
        fitting: "{1: d}",
    },
    Shape {
        ty: PAIRS,
        value: "[([], 1) if c else ([], 2)]",
        path: "x[0][0]",
        beside: &["[(d, 0), ([], 1) if c else ([], 2)]"],
        parts: &["x.append((d, 1))", "x[0] = (d, 1)"],
        fitting: "[(d, 1)]",
    },
];

fn function(shape: &Shape, lines: &[&str], result: &str) -> String {
    let mut source = format!("fn take(a: {ty}):\n    pass\n", ty = shape.ty);
    source.push_str(&format!(
        "fn f(c: bool, d: list[int], w: {}){result}:\n",
        shape.ty
    ));
    for line in lines {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The type of `x` is read from the message of a last line that refuses it.
const REFUSED: &str = "k: str = x";

/// The evidence makes the program pass, and `x` then has the written type.
fn passes(shape: &Shape, value: &str, evidence: &[&str], result: &str) {
    let lines = |first: &str| {
        let mut lines = vec![first.to_owned()];
        lines.extend(evidence.iter().map(|line| (*line).to_owned()));
        lines
    };
    let open = lines(&format!("x = {value}"));
    let written = lines(&format!("x: {} = {value}", shape.ty));
    let source = |lines: &[String]| {
        let lines: Vec<_> = lines.iter().map(String::as_str).collect();
        function(shape, &lines, result)
    };
    let found = answer(&source(&open));
    assert!(found.messages.is_empty(), "{:?}", found.messages);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    // The type is that of the written form.
    let refused = |mut lines: Vec<String>| {
        let at = if result.is_empty() {
            lines.len()
        } else {
            lines.len() - 1
        };
        lines.insert(at, REFUSED.to_owned());
        let source = source(&lines);
        answer(&source)
            .messages
            .into_iter()
            .map(|(code, range, words)| (code, at_line(&source, range.start), words))
            .collect::<Vec<_>>()
    };
    let expected = refused(written);
    assert_eq!(expected.len(), 1, "{expected:?}");
    assert_eq!(refused(open), expected);
}

fn each(run: impl Fn(&mut Cases, &Shape)) {
    let mut cases = Cases::default();
    for shape in &SHAPES {
        run(&mut cases, shape);
    }
    cases.finish();
}

#[test]
fn an_item_beside_the_empty_list_settles_it() {
    each(|cases, shape| {
        for value in shape.beside {
            cases.case(value, || passes(shape, value, &[], ""));
        }
    });
}

#[test]
fn an_item_that_is_added_or_written_settles_it() {
    each(|cases, shape| {
        for line in shape.parts {
            cases.case(format!("{}; {line}", shape.value), || {
                passes(shape, shape.value, &[line], "");
            });
        }
    });
}

#[test]
fn an_item_that_is_added_to_the_empty_list_settles_it() {
    each(|cases, shape| {
        let line = format!("{}.append(1)", shape.path);
        cases.case(format!("{}; {line}", shape.value), || {
            passes(shape, shape.value, &[&line], "");
        });
    });
}

#[test]
fn an_argument_and_a_result_settle_it() {
    each(|cases, shape| {
        cases.case(format!("{}; take(x)", shape.value), || {
            passes(shape, shape.value, &["take(x)"], "");
        });
        cases.case(format!("{}; return x", shape.value), || {
            let result = format!(" -> {}", shape.ty);
            passes(shape, shape.value, &["return x"], &result);
        });
    });
}

#[test]
fn an_assignment_an_arm_and_a_comparison_settle_it() {
    each(|cases, shape| {
        let assigned = format!("y = {}", shape.fitting);
        for evidence in [
            vec![assigned.as_str(), "y = x"],
            vec![assigned.as_str(), "x = y"],
            vec!["x = w"],
            vec!["_ = x if c else w"],
            vec!["_ = w if c else x"],
            vec!["_ = x == w"],
            vec!["_ = w == x"],
        ] {
            cases.case(format!("{}; {evidence:?}", shape.value), || {
                passes(shape, shape.value, &evidence, "");
            });
        }
    });
}

#[test]
fn evidence_that_does_not_fit_names_the_first_evidence() {
    each(|cases, shape| {
        let source = format!(
            "fn f(c: bool, d: list[int]):\n    x = {}\n    {path}.append(1)\n    {path}.append(«\"a\"»)\n",
            shape.value,
            path = shape.path
        );
        cases.case(&source, || {
            let value = within(&source, &["M2008"]);
            let example = Example::new(&source);
            let first = at_line(&example.source, example.source.find(".append(1)").unwrap()).0;
            let related: Vec<_> = value["related"]
                .as_array()
                .unwrap()
                .iter()
                .map(|place| place["span"]["start"]["line"].as_u64().unwrap() as usize)
                .collect();
            assert!(related.contains(&first), "{}: {value}", words(&value));
        });
    });
}

#[test]
fn without_evidence_there_is_one_message_at_the_name() {
    each(|cases, shape| {
        let source = format!("fn f(c: bool, d: list[int]):\n    «x» = {}\n", shape.value);
        cases.case(&source, || {
            let example = Example::new(&source);
            let found = answer(&example.source);
            assert_eq!(found.codes(), ["M2007"], "{:?}", found.messages);
            assert_eq!(
                found.messages[0].1, example.primary[0],
                "{:?}",
                found.messages
            );
        });
    });
}

#[test]
fn two_values_stay_two() {
    let source = "fn f(d: list[int], s: list[str]):\n    x = [([], 1)]\n    y = [([], 1)]\n    x.append((d, 1))\n    y.append((s, 1))\n";
    let found = answer(source);
    assert!(found.messages.is_empty(), "{:?}", found.messages);
}

#[test]
fn a_list_that_would_contain_itself_is_refused() {
    for lines in [
        "x = []\n    x.append(x)",
        "x = [([], 1)]\n    x[0][0].append(x)",
        "x = [{1: []}]\n    x[0][1].append(x)",
    ] {
        let source = format!("fn f():\n    {lines}\n");
        let found = answer(&source);
        assert!(!found.messages.is_empty(), "{source}");
    }
}

#[test]
fn the_side_that_a_message_blames_does_not_change_from_run_to_run() {
    let source = "fn f(c: bool, d: list[int], s: list[str]):\n    x = [([], 1)]\n    y = [(s, 1)]\n    if c:\n        x.append((d, 1))\n    else:\n        x = y\n    z = x\n    _ = z\n";
    let parsed = Source::new(FILE, source);
    assert!(syntax::parse(&parsed).diagnostics.is_empty());
    let first: Vec<_> = answer(source).messages;
    assert!(!first.is_empty(), "nothing is refused");
    for _ in 0..40 {
        assert_eq!(answer(source).messages, first);
    }
}
