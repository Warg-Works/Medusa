//! M27.5.1: a use reaches every empty list inside a value (D-45, D-47).
//! @spec FR-3, NFR-2
mod every;
mod nested;
mod semantics;
mod support;
mod written;
use every::{Cases, answer, at_line};
use nested::{Shape, shapes};
use written::{answers, codes, function, program, said, same};

/// A program of the finding, the types that are written, and the codes of that form.
type Finding = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
);

fn like_the_written(findings: &[Finding]) {
    let mut cases = Cases::default();
    for (lines, types, expected) in findings {
        cases.case(lines.replace('\n', "; "), || {
            answers(lines, types, expected);
        });
    }
    cases.finish();
}

const NUMBERS: (&str, &str) = ("x", "list[list[int]]");

#[test]
fn a_list_of_tuples_with_one_empty_list_inside() {
    like_the_written(&[
        (
            "rows = [(\"a\", [\"x\"]), (\"b\", [])]",
            &[("rows", "list[tuple[str, list[str]]]")],
            &[],
        ),
        (
            "x = [([], 1), (d, 2)]",
            &[("x", "list[tuple[list[int], int]]")],
            &[],
        ),
        (
            "x = {1: (d, 1), 2: ([], 2)}",
            &[("x", "dict[int, tuple[list[int], int]]")],
            &[],
        ),
        (
            "x = [(1, []), (2, [1])]",
            &[("x", "list[tuple[int, list[int]]]")],
            &[],
        ),
        (
            "z = ([], 1)\n_ = z == (d, 2)",
            &[("z", "tuple[list[int], int]")],
            &[],
        ),
        (
            "x: tuple[list[int], int] = ([], 1)\nz = [x, ([], 1)]",
            &[("z", "list[tuple[list[int], int]]")],
            &[],
        ),
    ]);
}

#[test]
fn a_discarded_list_of_tuples_passes() {
    let mut cases = Cases::default();
    for lines in [
        "_ = [([], 1), (d, 2)]",
        "_ = {1: (d, 1), 2: ([], 2)}",
        "_ = [(1, []), (2, [1])]",
    ] {
        cases.case(lines, || {
            assert_eq!(said(&function(lines)), [], "{lines}");
        });
    }
    cases.finish();
}

#[test]
fn a_comprehension_of_empty_lists_takes_a_type() {
    like_the_written(&[
        ("x = [[] for q in d]\nx.append(d)", &[NUMBERS], &[]),
        ("x = [[] for q in d]\nx = [d]", &[NUMBERS], &[]),
        ("x = [[] for q in d]\ny = x\ny.append([1])", &[NUMBERS], &[]),
        (
            "x = [(q, []) for q in d]\nx.append((1, d))",
            &[("x", "list[tuple[int, list[int]]]")],
            &[],
        ),
    ]);
}

/// A use of a value: what is declared for it, the result of the function and its lines.
struct Use {
    declared: String,
    result: String,
    lines: String,
}

fn lines(lines: String) -> Use {
    Use {
        declared: String::new(),
        result: String::new(),
        lines,
    }
}

const ITEM: &str = "\"a\"";

/// Each use of the value `v` that gives the empty list inside it the item type `str`.
/// `returns` says whether `v` can be the result, and `assigned` whether it can be written.
fn uses(v: &str, shape: &Shape, returns: bool, assigned: bool) -> Vec<Use> {
    let (ty, full) = (shape.ty("str"), shape.filled(ITEM));
    let mut all: Vec<_> = [
        format!("k: {ty} = {v}"),
        format!("k: {ty}? = {v}"),
        format!("_ = {v} == {full}"),
        format!("_ = [{v}, {full}]"),
        format!("_ = [{full}, {v}]"),
        format!("_ = {v} if c else {full}"),
        format!("_ = {{1: {full}, 2: {v}}}"),
    ]
    .into_iter()
    .map(lines)
    .collect();
    all.push(Use {
        declared: format!("fn take(a: {ty}) -> int = 0\n"),
        result: String::new(),
        lines: format!("_ = take({v})"),
    });
    if returns {
        for option in ["", "?"] {
            all.push(Use {
                declared: String::new(),
                result: format!(" -> {ty}{option}"),
                lines: format!("return {v}"),
            });
        }
    }
    if assigned {
        all.push(lines(format!("{v} = {full}")));
    }
    match shape.inner() {
        None => {
            all.push(lines(format!("{v}.append({ITEM})")));
            all.push(lines(format!("{v}[0] = {ITEM}")));
            all.push(lines(format!("for e in {v}:\n    k: str = e")));
        }
        Some(inner) => {
            let item = inner.filled(ITEM);
            if shape.list_like() {
                all.push(lines(format!("{v}.append({item})")));
            }
            if shape.writable() {
                all.push(lines(format!("{v}{} = {item}", shape.step())));
            }
        }
    }
    all
}

/// The value at each level of `shape`, read from `base`, with the shape of its parent.
fn levels<'a>(base: &str, shape: &'a Shape) -> Vec<(String, &'a Shape, Option<&'a Shape>)> {
    let mut all = vec![(base.to_owned(), shape, None)];
    let (mut path, mut parent) = (base.to_owned(), shape);
    while let Some(inner) = parent.inner() {
        path.push_str(parent.step());
        all.push((path.clone(), inner, Some(parent)));
        parent = inner;
    }
    all
}

/// One case: `made` builds `x` and what reads it, and the use follows it.
fn case(cases: &mut Cases, shape: &Shape, made: &str, one: &Use, indented: bool) {
    let used = if indented {
        one.lines.replace('\n', "\n    ")
    } else {
        one.lines.clone()
    };
    let between = if indented { "\n    " } else { "\n" };
    let body = format!("x = {}{made}{between}{used}", shape.literal());
    cases.case(body.replace('\n', "; "), || {
        let full = body.replacen("x = ", &format!("x: {} = ", shape.ty("str")), 1);
        let full = program(&one.declared, &one.result, &full);
        assert_eq!(codes(&said(&full)), [""; 0], "the written form:\n{full}");
        same(&program(&one.declared, &one.result, &body), &full);
    });
}

#[test]
fn a_use_at_every_level_of_a_value() {
    let mut cases = Cases::default();
    for shape in shapes() {
        for (v, part, parent) in levels("x", &shape) {
            let assigned = parent.is_none_or(Shape::writable);
            for one in uses(&v, part, true, assigned) {
                case(&mut cases, &shape, "", &one, false);
            }
        }
    }
    cases.finish();
}

/// The ways from `x` to another value: the lines, the name, the first level that it
/// has, and whether the uses stand in a loop.
fn ways(shape: &Shape) -> Vec<(&'static str, &'static str, usize, bool)> {
    let mut all = vec![("\ny = x", "y", 0, false)];
    if shape.list_like() {
        all.push(("\ny = x.copy()", "y", 0, false));
        all.push(("\ny = [a for a in x]", "y", 0, false));
        all.push(("\ny = x[0 to 1]", "y", 1, false));
        all.push(("\nfor a in x:", "a", 1, true));
    }
    all
}

/// A fixed choice: each use at each level goes one of the ways, in turn.
#[test]
fn a_use_through_another_value() {
    let mut cases = Cases::default();
    let mut turn = 0;
    for shape in shapes() {
        let ways = ways(&shape);
        for (depth, (v, part, parent)) in levels("x", &shape).into_iter().enumerate() {
            let count = uses(&v, part, false, false).len() + 1;
            for index in 0..count {
                let open: Vec<_> = ways.iter().filter(|way| depth >= way.2).collect();
                let (made, name, first, indented) = *open[turn % open.len()];
                turn += 1;
                // A slice and a loop variable have no name for the level of `x`.
                let v = match (first, indented) {
                    (1, true) => v.replacen(&format!("x{}", shape.step()), name, 1),
                    _ => v.replacen('x', name, 1),
                };
                // The item of a slice or of a loop is not written.
                let assigned = depth > first && parent.is_some_and(Shape::writable)
                    || depth == 0 && first == 0;
                let returns = !indented && first == 0;
                if let Some(one) = uses(&v, part, returns, assigned).get(index) {
                    case(&mut cases, &shape, made, one, indented);
                }
            }
        }
    }
    cases.finish();
}

// The second tuple is refused, as with a written type: its plain item gives `x` none.
#[test]
fn a_plain_item_in_a_tuple_decides_nothing() {
    like_the_written(&[
        (
            "x = []\nfor a in x:\n    _ = [(a, 1), (1, 1)]\nx.append(u8(1))",
            &[("x", "list[u8]")],
            &["M2008"],
        ),
        (
            "x = []\nfor a in x:\n    _ = [(a, 1), (1, 1)]\nx.append(1.5)",
            &[("x", "list[float]")],
            &["M2008"],
        ),
    ]);
}

#[test]
fn a_read_item_beside_a_list_and_as_a_key_decides() {
    like_the_written(&[
        ("x = []\n_ = x[0] == d", &[NUMBERS], &[]),
        ("x = []\n_ = [x[0], d]", &[NUMBERS], &[]),
        (
            "x = []\nfor a in x:\n    m[a] = \"a\"",
            &[("x", "list[int]")],
            &[],
        ),
        ("x = []\n_ = m[x[0]]", &[("x", "list[int]")], &[]),
        (
            "x = []\n_ = m[x[0]]\nx.append(\"s\")",
            &[("x", "list[int]")],
            &["M2008"],
        ),
    ]);
}

/// One M2007 at the name, and nothing else.
fn asks_for(cases: &mut Cases, lines: &str, name: &str) {
    cases.case(lines.replace('\n', "; "), || {
        let source = function(lines);
        let found = answer(&source);
        assert_eq!(found.codes(), ["M2007"], "{:?}\n{source}", found.messages);
        let range = found.messages[0].1.clone();
        assert_eq!(&source[range.clone()], name, "{source}");
        let line = source.lines().nth(at_line(&source, range.start).0 - 1);
        assert!(
            line.unwrap().trim_start().starts_with(name),
            "not where {name} is made:\n{source}"
        );
    });
}

#[test]
fn a_condition_a_search_and_an_index_decide_nothing() {
    let mut cases = Cases::default();
    for lines in [
        "x = []\nif x[0]:\n    pass",
        "x = []\n_ = d in x",
        "x = []\n_ = d[x[0]]",
    ] {
        asks_for(&mut cases, lines, "x");
    }
    cases.finish();
}

#[test]
fn a_key_of_a_dictionary_reaches_its_list() {
    like_the_written(&[
        (
            "g = {1: []}\nfor k in g:\n    g[k].append(1)",
            &[("g", "dict[int, list[int]]")],
            &[],
        ),
        (
            "g = {q: [] for q in d}\nfor k in g:\n    g[k].append(1)",
            &[("g", "dict[int, list[int]]")],
            &[],
        ),
    ]);
}

#[test]
fn a_set_inside_a_tuple_takes_its_type() {
    like_the_written(&[(
        "v = {panic(\"p\") for i in d}\nt = (v, 1)\nt = (s, 2)",
        &[("v", "set[int]")],
        &[],
    )]);
}

/// One message with this code at this text, and nothing else.
fn only(cases: &mut Cases, lines: &str, code: &str, at: &str) {
    cases.case(lines.replace('\n', "; "), || {
        let source = function(lines);
        let found = answer(&source);
        assert_eq!(found.codes(), [code], "{:?}\n{source}", found.messages);
        assert_eq!(&source[found.messages[0].1.clone()], at, "{source}");
    });
}

#[test]
fn a_wrong_depth_is_named() {
    let mut cases = Cases::default();
    for lines in [
        "x = [[]]\nx.append(1)",
        "x = [[] for q in d]\nx.append(1)",
        "x: list[list[int]] = [[] for q in d]\nx.append(1)",
    ] {
        only(&mut cases, lines, "M2008", "1");
    }
    cases.finish();
}

#[test]
fn a_failed_filter_brings_no_second_message() {
    let mut cases = Cases::default();
    for lines in [
        "x = [[] for q in d if 1]\nx.append(d)",
        "x: list[list[int]] = [[] for q in d if 1]\nx.append(d)",
    ] {
        only(&mut cases, lines, "M2032", "1");
    }
    cases.finish();
}

#[test]
fn nothing_goes_back_through_a_filter() {
    let mut cases = Cases::default();
    asks_for(
        &mut cases,
        "x = [[]]\ny = [a for a in x if c]\ny.append(d)",
        "x",
    );
    cases.finish();
}

#[test]
fn a_place_that_takes_more_than_one_type_decides_nothing() {
    let mut cases = Cases::default();
    asks_for(
        &mut cases,
        "x: list[int?] = []\nz = []\nx.append(z[0])",
        "z",
    );
    asks_for(&mut cases, "z = []\nk: list[int] | list[str] = z", "z");
    cases.finish();
}
