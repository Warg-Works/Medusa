//! M4.2.2: each access names its place and its kind, in the order of the graph.
//! Also the variable of a `for` and the one identity of a variable (M4.2.1).
//! @spec FR-11

use report::Source;
use std::ops::Range;

struct Found {
    kind: &'static str,
    place: String,
    range: Range<usize>,
    variable: Range<usize>,
}

/// The accesses inside the function `f` of a program without a message. The read of a
/// function that is called by its name is left aside.
fn accesses(source: &str) -> Vec<Found> {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    let codes: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| (d.code, d.message.clone()))
        .collect();
    assert!(codes.is_empty(), "{codes:?} in\n{source}");
    let from = source.find("fn f(").unwrap();
    checked
        .accesses()
        .into_iter()
        .map(|a| Found {
            kind: a.kind,
            place: a.place.to_string(),
            range: a.range.start as usize..a.range.end as usize,
            variable: a.variable.start as usize..a.variable.end as usize,
        })
        .filter(|a| a.range.start >= from && !source[..a.variable.start].ends_with("fn "))
        .collect()
}

fn seen(source: &str) -> Vec<(&'static str, String)> {
    accesses(source)
        .into_iter()
        .map(|a| (a.kind, a.place))
        .collect()
}

/// Exactly these accesses in this order. A place or a kind may be written as `one|other`.
fn are(source: &str, expected: &[(&str, &str)]) {
    let found = seen(source);
    let fits = |pattern: &str, word: &str| pattern.split('|').any(|one| one == word);
    assert!(
        found.len() == expected.len()
            && found
                .iter()
                .zip(expected)
                .all(|((kind, place), (k, p))| fits(k, kind) && fits(p, place)),
        "expected {expected:?}\nfound    {found:?}\nin\n{source}"
    );
}

fn function(params: &str, lines: &str) -> String {
    let mut source = format!("fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn a_value_is_copied_or_moved_as_its_type_says() {
    are(
        &function("", "n = 1\nm = n\na = [1]\nb = a\n_ = b"),
        &[
            ("assign", "n"),
            ("copy", "n"),
            ("assign", "m"),
            ("assign", "a"),
            ("move", "a"),
            ("assign", "b"),
            ("move", "b"),
        ],
    );
    are(
        &function("", "a = \"x\"\nb = [a]\nc = (b, 1)\n_ = c"),
        &[
            ("assign", "a"),
            ("move", "a"),
            ("assign", "b"),
            ("move", "b"),
            ("assign", "c"),
            ("move", "c"),
        ],
    );
    are(
        &function("", "x: int\nx = 1\n_ = x"),
        &[("assign", "x"), ("copy", "x")],
    );
}

#[test]
fn operators_and_conditions_read() {
    are(
        &function(
            "n: int, m: int, c: bool",
            "x = n + m\nif c:\n    y = -x\nwhile x > 0:\n    x = x - 1",
        ),
        &[
            ("read", "n"),
            ("read", "m"),
            ("assign", "x"),
            ("read", "c"),
            ("read", "x"),
            ("assign", "y"),
            ("read", "x"),
            ("read", "x"),
            ("assign", "x"),
        ],
    );
    are(
        &function("a: str, m: dict[str, int]", "b = a in m\n_ = $\"{a} {b}\""),
        &[
            ("read", "a"),
            ("read", "m"),
            ("assign", "b"),
            ("read", "a"),
            ("read", "b"),
        ],
    );
}

#[test]
fn a_return_and_the_value_of_a_break_take() {
    are(
        "fn f(owned a: str) -> str:\n    return a\n",
        &[("move", "a")],
    );
    are("fn f(n: int) -> int:\n    return n\n", &[("copy", "n")]);
    are(
        &function("", "s = \"a\"\nt = loop:\n    break s\n_ = t"),
        &[
            ("assign", "s"),
            ("move", "s"),
            ("assign", "t"),
            ("move", "t"),
        ],
    );
}

#[test]
fn each_arm_of_a_conditional_value_takes_its_own() {
    are(
        &function("c: bool", "a = \"x\"\nb = \"y\"\ny = a if c else b\n_ = y"),
        &[
            ("assign", "a"),
            ("assign", "b"),
            ("read", "c"),
            ("move", "a"),
            ("move", "b"),
            ("assign", "y"),
            ("move", "y"),
        ],
    );
}

#[test]
fn parentheses_move_and_line_breaks_change_nothing() {
    for line in [
        "y = (a)",
        "y = ((a))",
        "y = move a",
        "y = (move a)",
        "y = (\n    a\n)",
        "y = move (a)",
    ] {
        are(
            &function("", &format!("a = \"x\"\n{line}\n_ = y")),
            &[
                ("assign", "a"),
                ("move", "a"),
                ("assign", "y"),
                ("move", "y"),
            ],
        );
    }
    // `move` ends a number as well (D-49).
    are(
        &function("", "n = 1\ny = move n\n_ = y"),
        &[
            ("assign", "n"),
            ("move", "n"),
            ("assign", "y"),
            ("copy", "y"),
        ],
    );
    are(
        &function("", "a = [1]\ndrop(a)"),
        &[("assign", "a"), ("move", "a")],
    );
}

const CALLED: &str = "fn take(owned x: list[int]):\n    pass\nfn look(x: list[int]):\n    pass\nfn bump(write x: int):\n    x += 1\nfn dup(copy x: int):\n    pass\n";

#[test]
fn an_argument_is_used_as_its_parameter_says() {
    are(
        &format!(
            "{CALLED}{}",
            function(
                "",
                "a = [1]\nlook(a)\ntake(move a)\nn = 1\nbump(n)\ndup(n)\nprint(n)"
            )
        ),
        &[
            ("assign", "a"),
            ("read", "a"),
            ("move", "a"),
            ("assign", "n"),
            ("change", "n"),
            ("copy", "n"),
            ("read", "n"),
        ],
    );
}

#[test]
fn a_method_reads_or_changes_its_receiver_behind_its_arguments() {
    are(
        &function(
            "write xs: list[int], s: str",
            "xs.append(len(xs))\nxs.reverse()\np = s.split(\",\")\nq = xs.pop()\ne = xs.is_empty()",
        ),
        &[
            ("read", "xs"),
            ("change", "xs"),
            ("change", "xs"),
            ("read", "s"),
            ("assign", "p"),
            ("change", "xs"),
            ("assign", "q"),
            ("read", "xs"),
            ("assign", "e"),
        ],
    );
    are(
        &function("write ys: list[str]", "t = \"b\"\nys.append(t)"),
        &[("assign", "t"), ("move", "t"), ("change", "ys")],
    );
}

const RECORD: &str = "record P:\n    name: str\n    tags: list[str]\n    n: int\n";

#[test]
fn a_field_is_a_place_of_its_own() {
    are(
        &format!(
            "{RECORD}{}",
            function(
                "write p: P",
                "_ = p.n\np.n = 2\np.tags.append(\"a\")\n_ = len(p.name)\np.name = \"b\""
            )
        ),
        &[
            ("copy", "p.n"),
            ("change", "p.n"),
            ("change", "p.tags"),
            ("read", "p.name"),
            ("change", "p.name"),
        ],
    );
    are(
        &format!(
            "{RECORD}{}",
            function(
                "",
                "p = P(\"a\", [\"t\"], 1)\nw = move p.name\nv = p.tags\n_ = (w, v)"
            )
        ),
        &[
            ("assign", "p"),
            ("move", "p.name"),
            ("assign", "w"),
            ("move", "p.tags"),
            ("assign", "v"),
            ("move", "w"),
            ("move", "v"),
        ],
    );
}

#[test]
fn an_element_is_any_element_of_its_collection() {
    are(
        &function("xs: list[int], i: int", "y = xs[i]\n_ = xs[0]\n_ = y"),
        &[
            ("read", "i"),
            ("copy", "xs[_]"),
            ("assign", "y"),
            ("copy", "xs[_]"),
            ("copy", "y"),
        ],
    );
    are(
        &function("write xs: list[int], i: int", "xs[0] = i"),
        &[("copy", "i"), ("change", "xs[_]|xs")],
    );
    are(
        &function("write xs: list[int], i: int", "xs[i] += 2"),
        &[("read", "i"), ("read", "xs[_]"), ("change", "xs[_]|xs")],
    );
    are(
        &function("write g: list[list[int]]", "g[0][1] = 3\n_ = g[1][0]"),
        &[("change", "g[_][_]|g[_]"), ("copy", "g[_][_]")],
    );
    are(
        &function("names: list[str]", "_ = names[0].copy()\n_ = len(names[1])"),
        &[("read", "names[_]"), ("read", "names[_]")],
    );
    are(
        &function("xs: list[int], i: int", "_ = len(xs[0 to i])").replace("_ = len", "n = len"),
        &[("read", "i"), ("read", "xs|xs[_]"), ("assign", "n")],
    );
}

#[test]
fn a_part_of_a_tuple_is_named_by_its_index() {
    are(
        &function(
            "",
            "t = (1, \"a\")\n_ = t[0]\nu = t[1]\nt[1] = \"b\"\n_ = (t, u)",
        ),
        &[
            ("assign", "t"),
            ("copy", "t[0]"),
            ("move", "t[1]"),
            ("assign", "u"),
            ("change", "t[1]"),
            ("move", "t"),
            ("move", "u"),
        ],
    );
}

#[test]
fn an_assignment_to_a_key_takes_the_key_and_the_value() {
    let source = function("write d: dict[str, str]", "k = \"a\"\nv = \"b\"\nd[k] = v");
    let mut found = seen(&source);
    assert_eq!(found.len(), 5, "{found:?}");
    let last = found.pop().unwrap();
    assert!(
        last.0 == "change" && ["d", "d[_]"].contains(&last.1.as_str()),
        "{last:?}"
    );
    found[2..].sort();
    let found: Vec<_> = found.iter().map(|(k, p)| (*k, p.as_str())).collect();
    assert_eq!(
        found,
        [
            ("assign", "k"),
            ("assign", "v"),
            ("move", "k"),
            ("move", "v")
        ]
    );
    are(
        &function("write d: dict[str, int]", "k = \"a\"\nd[k] += 1\n_ = k"),
        &[
            ("assign", "k"),
            ("read", "k"),
            ("read", "d[_]"),
            ("change", "d[_]|d"),
            ("move", "k"),
        ],
    );
}

#[test]
fn several_targets_take_all_values_first() {
    are(
        &function("", "a = \"x\"\nb = \"y\"\na, b = b, a\n_ = (a, b)"),
        &[
            ("assign", "a"),
            ("assign", "b"),
            ("move", "b"),
            ("move", "a"),
            ("assign", "a"),
            ("assign", "b"),
            ("move", "a"),
            ("move", "b"),
        ],
    );
}

#[test]
fn the_variable_of_a_for_gets_its_value_in_the_loop() {
    are(
        &function("", "xs = [\"a\"]\nfor v in xs:\n    print(v)"),
        &[
            ("assign", "xs"),
            ("read", "xs"),
            ("assign", "v"),
            ("read", "v"),
        ],
    );
    are(
        &function("", "xs = [\"a\"]\nfor v in move xs:\n    print(v)"),
        &[
            ("assign", "xs"),
            ("move", "xs"),
            ("assign", "v"),
            ("read", "v"),
        ],
    );
    are(
        &function("n: int", "for i in 0 to n:\n    print(i)"),
        &[("read", "n"), ("assign", "i"), ("read", "i")],
    );
    are(
        &function("", "g = (x for x in 0 to 3)\nfor v in g:\n    print(v)")
            .replace("(x for x in 0 to 3)", "(1 for _ in 0 to 3)"),
        &[
            ("assign", "g"),
            ("move", "g"),
            ("assign", "v"),
            ("read", "v"),
        ],
    );
    are(
        &function("words: list[str]", "ys = [w.copy() for w in words]\n_ = ys"),
        &[
            ("read", "words"),
            ("assign", "w"),
            ("read", "w"),
            ("assign", "ys"),
            ("move", "ys"),
        ],
    );
}

#[test]
fn a_captured_variable_is_read_where_the_closure_stands() {
    let source = function(
        "n: int",
        "h = fn (z: int) -> int:\n    return z + n\n_ = h(1)",
    );
    let found = seen(&source);
    let read = found.iter().position(|(k, p)| *k == "read" && p == "n");
    let made = found.iter().position(|(k, p)| *k == "assign" && p == "h");
    assert!(read.is_some() && made.is_some() && read < made, "{found:?}");
    assert!(found.contains(&("read", "h".to_owned())), "{found:?}");
}

#[test]
fn an_access_covers_the_place_and_points_at_its_declaration() {
    let source = format!(
        "{RECORD}fn f(write p: P, write xs: list[int], i: int):\n    n = i\n    p.n = n\n    xs[i] = (n)\n    _ = len(\n        p.name\n    )\n"
    );
    for access in accesses(&source) {
        let words: String = source[access.range.clone()]
            .replace("move ", "")
            .chars()
            .filter(|c| !matches!(c, '(' | ')' | ' ' | '\n'))
            .collect();
        let root = access.place.split(['.', '[']).next().unwrap();
        if access.place.contains("[_]") {
            assert!(
                words.starts_with(&format!("{root}[")),
                "{words} for {}",
                access.place
            );
        } else {
            assert_eq!(words, access.place, "{source}");
        }
        assert_eq!(&source[access.variable.clone()], root, "{source}");
        // The declaration is the first place of the name in `f`.
        let declared = if root == "n" {
            source.find("    n = i").unwrap() + 4
        } else {
            let head = source.find("fn f(").unwrap();
            let line = &source[head..source[head..].find('\n').unwrap() + head];
            head + line.find(&format!("{root}:")).unwrap()
        };
        assert_eq!(access.variable.start, declared, "{}", access.place);
    }
}

#[test]
fn a_variable_keeps_one_identity_from_its_declaration_on() {
    for source in [
        function(
            "c: bool",
            "n = 1\nif c:\n    n = f32(n)\nelse:\n    n = f32(n)\nprint(n)",
        ),
        function("", "n = 1\nn = f32(n)\nn = f64(n)\nprint(n)"),
        function(
            "c: bool",
            "n = 1\nif c:\n    n = f32(n)\n    n = i64(n, mode=truncate)\nprint(n)",
        ),
    ] {
        let declared = source.find("    n = 1").unwrap() + 4;
        for access in accesses(&source).iter().filter(|a| a.place == "n") {
            assert_eq!(access.variable, declared..declared + 1, "{source}");
        }
    }
    // A name of a nested block that is declared again is another variable.
    let source = function(
        "c: bool",
        "n = 1\nif c:\n    n: str = \"a\"\n    print(n)\nprint(n)",
    );
    let found: Vec<_> = accesses(&source)
        .into_iter()
        .filter(|a| a.place == "n")
        .map(|a| a.variable.start)
        .collect();
    let (outer, inner) = (
        source.find("    n = 1").unwrap() + 4,
        source.find("n: str").unwrap(),
    );
    assert_eq!(found, [outer, inner, inner, outer], "{source}");
}
