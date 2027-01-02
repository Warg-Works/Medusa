//! M27.4.1: a function is checked again with the types that it found (D-45, D-46).
//! @spec FR-3, FR-4, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, at_line, within};
use findings::at;
use report::Source;
use semantics::FILE;
use std::time::{Duration, Instant};

const HEAD: &str = "fn gi(a: int) -> int = a
fn gl(a: list[int]) -> int = 0
fn gs(a: set[int]) -> int = 0
fn f(d: list[int], s: set[int], c: bool, n: int):
";

fn function(lines: &str) -> String {
    let mut source = HEAD.to_owned();
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The same lines with the type of each named value written at its first assignment.
fn written(lines: &str, types: &[(&str, &str)]) -> String {
    let mut lines: Vec<_> = lines.lines().map(str::to_owned).collect();
    for (name, ty) in types {
        let start = format!("{name} = ");
        let line = lines
            .iter_mut()
            .find(|line| line.trim_start().starts_with(&start))
            .unwrap_or_else(|| panic!("no assignment of {name}"));
        let at = line.len() - line.trim_start().len() + name.len();
        line.insert_str(at, &format!(": {ty}"));
    }
    lines.join("\n")
}

/// A message without the name of the list: code, line, characters to the end of the
/// line, which a written type in front does not change, and words.
type Said = (&'static str, usize, usize, String);

fn said(source: &str) -> Vec<Said> {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    let mut said: Vec<_> = found
        .messages
        .into_iter()
        .map(|(code, range, mut words)| {
            for name in ["x", "y", "z", "v"] {
                words = words.replace(&format!(" of {name} has"), " has");
            }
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

/// The program answers as its written form: messages and operations.
fn same(lines: &str, types: &[(&str, &str)]) {
    let open = function(lines);
    let full = function(&written(lines, types));
    assert_eq!(said(&open), said(&full), "written form:\n{full}");
    assert_eq!(recorded(&open), recorded(&full), "written form:\n{full}");
}

/// A program of a finding, the types that are found, and the codes of its written form.
type Finding = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
);

fn like_the_written(findings: &[Finding]) {
    let mut cases = Cases::default();
    for (lines, types, codes) in findings {
        cases.case(lines.replace('\n', "; "), || {
            let full = function(&written(lines, types));
            let given: Vec<_> = said(&full).into_iter().map(|m| m.0).collect();
            assert_eq!(given, *codes, "the written form:\n{full}");
            same(lines, types);
        });
    }
    cases.finish();
}

const X: (&str, &str) = ("x", "list[int]");

#[test]
fn a_write_into_a_dictionary_supplies_its_missing_side() {
    like_the_written(&[
        (
            "x = []\nv = {x[0]: panic(\"a\") for i in d}\nv[1] = \"a\"\nx.append(1)",
            &[X, ("v", "dict[int, str]")],
            &[],
        ),
        (
            "x = []\nv = {panic(\"a\"): x[0] for i in d}\nv[\"a\"] = 1\nx.append(1)",
            &[X, ("v", "dict[str, int]")],
            &[],
        ),
        (
            "v = {1: panic(\"x\") for i in d}\nx = []\nv[1] = x[0]\nx.append(1)",
            &[X, ("v", "dict[int, int]")],
            &[],
        ),
    ]);
}

#[test]
fn a_late_append_takes_a_fitting_number() {
    like_the_written(&[
        (
            "x = []\nv = [1, x[0]]\nv.append(2)\nx.append(1.5)",
            &[("x", "list[float]")],
            &[],
        ),
        (
            "x = []\nv = [a for a in x if True]\nv.append(2)\nx.append(1.5)",
            &[("x", "list[float]")],
            &[],
        ),
        (
            "x = []\nv = [1, x[0]]\nv.append(2)\nx.append(u8(1))",
            &[("x", "list[u8]")],
            &[],
        ),
    ]);
}

#[test]
fn a_name_takes_a_new_empty_list_before_its_type_is_found() {
    like_the_written(&[
        ("x = []\nv = [1, x[0]]\nv = []\nx.append(1)", &[X], &[]),
        (
            "x = []\nv = [a for a in x if True]\nv = []\nx.append(1)",
            &[X],
            &[],
        ),
    ]);
}

#[test]
fn a_late_append_infers_an_empty_list_argument() {
    like_the_written(&[
        (
            "x = []\nv = [a for a in x if True]\nv.append([])\nx.append(d)",
            &[("x", "list[list[int]]")],
            &[],
        ),
        (
            "x = []\nv = [a for a in x if True]\nv.append([])\nx.append(1)",
            &[X],
            &["M2008"],
        ),
    ]);
}

#[test]
fn a_wrong_item_of_a_copy_is_not_an_item_of_its_source() {
    let mut cases = Cases::default();
    for made in ["x.copy()", "[a for a in x]"] {
        let lines = format!("x = []\ny = {made}\nx.append(1)\ny.append(\"s\")");
        cases.case(&lines, || {
            same(&lines, &[X]);
            let source = function(&lines).replace("\"s\"", "«\"s\"»");
            let told = at(&source, &["M2008"]).pop().unwrap();
            assert!(!told.words().contains(" of x "), "{}", told.words());
            let line = told.value["related"][0]["span"]["start"]["line"].as_u64();
            assert_eq!(line, Some(7), "{}", told.value);
        });
    }
    cases.finish();
}

#[test]
fn a_failed_filter_supplies_no_type() {
    like_the_written(&[(
        "x = []\nv = [i for i in x if i > 0]\nv.append(1)\nx.append(\"a\")",
        &[("x", "list[str]")],
        &["M2014"],
    )]);
}

#[test]
fn a_slice_step_of_zero_is_reported_once() {
    like_the_written(&[
        (
            "x = []\nv = x.copy()\n_ = v[0 to 1 step 0]\nx.append(1)",
            &[X],
            &["M2018"],
        ),
        (
            "x = []\nv = [i for i in x]\n_ = v[0 to 1 step 0]\nx.append(1)",
            &[X],
            &["M2018"],
        ),
    ]);
}

#[test]
fn a_generator_set_or_dictionary_names_its_missing_member() {
    like_the_written(&[
        (
            "x = []\nv = (i for i in x)\nv.append(1, 2)\nx.append(1)",
            &[X],
            &["M2009"],
        ),
        (
            "x = []\nv = {i for i in x}\nv.append(1, 2)\nx.append(1)",
            &[X],
            &["M2009"],
        ),
        (
            "x = []\nv = {i: 1 for i in x}\nv.append(1, 2)\nx.append(1)",
            &[X],
            &["M2009"],
        ),
    ]);
}

/// The program answers as its written form, and the M2008 or M2030 in it is explained
/// by the line with this number among the lines of the function.
fn explained_by(lines: &str, types: &[(&str, &str)], code: &str, line: usize) {
    let full = function(&written(lines, types));
    let given: Vec<_> = said(&full).into_iter().map(|m| m.0).collect();
    assert_eq!(given, [code], "the written form:\n{full}");
    same(lines, types);
    let source = function(lines);
    let told = findings::report(&source, 1).pop().unwrap();
    let related: Vec<_> = told.value["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| place["span"]["start"]["line"].as_u64().unwrap() as usize)
        .collect();
    let first = HEAD.lines().count() + line;
    assert!(related.contains(&first), "{source}\n{}", told.value);
}

const STRINGS: [(&str, &str); 2] = [("x", "list[str]"), ("z", "list[str]")];

#[test]
fn the_first_use_decides_even_if_its_type_is_found_later() {
    let mut cases = Cases::default();
    for (lines, line) in [
        (
            "x = []\nz = []\ny = x.copy()\ny.append(z[0])\nx.append(1)\nz.append(\"s\")",
            4,
        ),
        (
            "x = []\nz = []\nx.append(z[0])\nx.append(1)\nz.append(\"s\")",
            3,
        ),
        (
            "x = []\nz = []\nfor q in d:\n    x.append(z[0])\n    x.append(1)\nz.append(\"s\")",
            4,
        ),
        (
            "x = []\nz = []\ny = x.copy()\nfor q in d:\n    y.append(z[0])\nx.append(1)\nz.append(\"s\")",
            5,
        ),
    ] {
        cases.case(lines.replace('\n', "; "), || {
            explained_by(lines, &STRINGS, "M2008", line);
        });
    }
    cases.finish();
}

#[test]
fn a_write_into_a_dictionary_is_the_first_use() {
    let mut cases = Cases::default();
    let lines = "v = {1: panic(\"x\") for i in d}\nx = []\nv[1] = x[0]\nv[1] = \"a\"\nx.append(1)";
    cases.case(lines, || {
        explained_by(lines, &[X, ("v", "dict[int, int]")], "M2030", 3);
    });
    let lines =
        "v = {1: panic(\"x\") for i in d}\nx = []\nv[1] = x[0]\nv[1] = \"a\"\nx.append(\"s\")";
    cases.case(lines, || {
        same(lines, &[("x", "list[str]"), ("v", "dict[int, str]")]);
    });
    cases.finish();
}

#[test]
fn the_next_use_decides_when_the_first_one_fails_or_has_no_type() {
    like_the_written(&[
        ("x = []\nx.append(missing)\nx.append(1)", &[X], &["M2002"]),
        ("x = []\nx.append(x[0])\nx.append(1)", &[X], &[]),
        ("x = []\nx.append(panic(\"a\"))\nx.append(1)", &[X], &[]),
        (
            "x = []\nz = []\nx.append(z[0])\nx.append(1)",
            &[X, ("z", "list[int]")],
            &[],
        ),
        (
            "x = []\ny = x.copy()\ny.append(missing)\ny.append(1)",
            &[X],
            &["M2002"],
        ),
    ]);
}

// The same over a table, so that other waiting lines are covered too.

/// A value over the open list `x`, and whether it passes the items of `x` on.
const LISTS: [(&str, bool); 7] = [
    ("[1, x[0]]", false),
    ("[a for a in x if True]", false),
    ("x.copy()", true),
    ("[a for a in x]", true),
    ("(a for a in x)", false),
    ("{a for a in x}", false),
    ("{a: 1 for a in x}", false),
];

/// A line behind the value, and the type that it gives a value that passes items on.
/// D-45: that line is then the first evidence.
const LINES: [(&str, Option<&str>); 14] = [
    ("v.append(2)", Some("list[int]")),
    ("v.append([])", None),
    ("v.append(\"s\")", Some("list[str]")),
    ("v.append(1, 2)", None),
    ("_ = v.nope", None),
    ("v = []", None),
    ("v[0] = 2", Some("list[int]")),
    ("_ = v[0 to 1 step 0]", None),
    ("_ = [q for q in v if q.nope]", None),
    ("_ = [q for q in v if missing]", None),
    ("_ = v == d", Some("list[int]")),
    ("_ = len(v)", None),
    ("_ = u8(v)", None),
    ("_ = gl(v)", Some("list[int]")),
];

/// Evidence at the end, and the type of `x` that it gives on its own.
const EVIDENCE: [(&str, &str); 5] = [
    ("1", "list[int]"),
    ("1.5", "list[float]"),
    ("u8(1)", "list[u8]"),
    ("\"a\"", "list[str]"),
    ("d", "list[list[int]]"),
];

fn table(list: usize) {
    let (value, passes) = LISTS[list];
    let mut cases = Cases::default();
    for (line, gives) in LINES {
        // A literal is no list of the items of `x`. D-46 does not say that `==` or a
        // parameter read through it, so these two lines are asked in another way.
        let literal = value.starts_with("[1");
        let line = if literal && line == "_ = v == d" {
            "_ = v == v"
        } else {
            line
        };
        for (evidence, found) in EVIDENCE {
            if literal && line == "_ = gl(v)" && evidence != "1" {
                continue;
            }
            // `[]` says that an item is a list, and not of what. Only `d` fits that;
            // the others are a clash, which M27.4.5 holds.
            if passes && line == "v.append([])" && evidence != "d" {
                continue;
            }
            let ty = match gives {
                Some(first) if passes => first,
                _ => found,
            };
            let lines = format!("x = []\nv = {value}\n{line}\nx.append({evidence})");
            cases.case(lines.replace('\n', "; "), || same(&lines, &[("x", ty)]));
        }
    }
    cases.finish();
}

#[test]
fn lines_behind_a_literal() {
    table(0);
}

#[test]
fn lines_behind_a_filtered_list() {
    table(1);
}

#[test]
fn lines_behind_a_copy() {
    table(2);
}

#[test]
fn lines_behind_a_comprehension() {
    table(3);
}

#[test]
fn lines_behind_a_generator() {
    table(4);
}

#[test]
fn lines_behind_a_set() {
    table(5);
}

#[test]
fn lines_behind_a_dictionary() {
    table(6);
}

#[test]
fn a_value_goes_to_a_parameter_when_its_type_is_found() {
    let mut cases = Cases::default();
    for (lines, ty) in [
        ("x = []\nv = [1, x[0]]\n_ = gl(v)\nx.append(1)", "list[int]"),
        ("x = []\nv = x.copy()\n_ = gl(v)\nx.append(1)", "list[int]"),
        (
            "x = []\nv = {a for a in x}\n_ = gs(v)\nx.append(1)",
            "list[int]",
        ),
        (
            "x = []\nv = [a for a in x if True]\n_ = gi(v[0])\nx.append(1)",
            "list[int]",
        ),
    ] {
        cases.case(lines.replace('\n', "; "), || same(lines, &[("x", ty)]));
    }
    cases.finish();
}

// Chains, in which each value gets its type from a neighbour.

const CHAIN: usize = 300;

/// `CHAIN` values made by `value`. `link` joins one to its neighbour, and `end` types
/// the one that has no neighbour to take it from.
fn chain(
    value: &str,
    link: impl Fn(usize, usize) -> String,
    end: impl Fn(usize) -> String,
    from_the_next: bool,
) -> String {
    let mut lines = String::new();
    for i in 0..CHAIN {
        lines.push_str(&format!("x{i} = {value}\n"));
    }
    if from_the_next {
        for i in 0..CHAIN - 1 {
            lines.push_str(&format!("{}\n", link(i, i + 1)));
        }
        lines.push_str(&end(CHAIN - 1));
    } else {
        for i in 1..CHAIN {
            lines.push_str(&format!("{}\n", link(i, i - 1)));
        }
        lines.push_str(&end(0));
    }
    function(&lines)
}

/// Both directions pass, with the type at the first value, in less than 5 seconds.
fn chains(
    value: &str,
    ty: &str,
    link: impl Fn(usize, usize) -> String,
    end: impl Fn(usize) -> String,
) {
    let mut cases = Cases::default();
    for from_the_next in [true, false] {
        let text = chain(value, &link, &end, from_the_next);
        cases.case(format!("from the next one: {from_the_next}"), || {
            let source = Source::new(FILE, &text);
            let parsed = syntax::parse(&source);
            assert!(parsed.diagnostics.is_empty());
            let start = Instant::now();
            // These programs are about types: ownership has tests of its own.
            let checked = check::types(&source, &parsed);
            let taken = start.elapsed();
            let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
            assert!(
                codes.is_empty(),
                "{} messages: {:?}",
                codes.len(),
                &codes[..1]
            );
            for name in ["x0 = ", "x150 = ", "x299 = "] {
                let at = text.find(name).unwrap();
                assert_eq!(checked.type_at(at as u32), Some(ty), "{name}");
            }
            let untyped = checked.operations().into_iter().filter(|o| o.ty.is_none());
            assert_eq!(untyped.count(), 0);
            assert!(taken < Duration::from_secs(5), "{taken:?}");
        });
    }
    cases.finish();
}

#[test]
fn a_chain_of_appends() {
    chains(
        "[]",
        "list[i64]",
        |i, other| format!("x{i}.append(x{other}[0])"),
        |i| format!("x{i}.append(1)"),
    );
}

#[test]
fn a_chain_of_writes_into_lists() {
    chains(
        "[]",
        "list[i64]",
        |i, other| format!("x{i}[0] = x{other}[0]"),
        |i| format!("x{i}.append(1)"),
    );
}

#[test]
fn a_chain_of_writes_into_dictionaries() {
    chains(
        "{1: panic(\"a\") for q in d}",
        "dict[i64, i64]",
        |i, other| format!("x{i}[1] = x{other}[1]"),
        |i| format!("x{i}[1] = 1"),
    );
}

#[test]
fn a_chain_of_assignments() {
    chains(
        "[]",
        "list[i64]",
        |i, other| format!("x{i} = x{other}"),
        |i| format!("x{i}.append(1)"),
    );
}

// Two places of a comprehension that no test held. Both pass before this module's repairs.

#[test]
fn an_item_behind_a_false_filter_is_never_judged_as_run() {
    let source = function("_ = [1 // 0 for i in d if False]");
    assert_eq!(said(&source), []);
}

#[test]
fn the_second_filter_of_a_clause_is_checked() {
    within(
        "fn f(d: list[int], c: bool):\n    _ = [i for i in d if c if «1»]\n",
        &["M2032"],
    );
}
