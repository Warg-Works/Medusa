//! M4.11.3: a closure and a caller see every origin. A closure that takes or changes a value
//! from outside is left out, however it reaches the value. A caller that hands a value that is
//! not fresh to a function that is left out is left out too.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod origins;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use origins::{CLAUSES, DECLARED, Held, ORIGINS, Said, WAYS, Way, Wrong, behind, inside, said};

const OUTER: &str = "record P:
    xs: list[str]
    rows: list[list[int]]
record Q:
    xs: list[int]
fn bump(write xs: list[int]):
    xs.append(1)
fn eat(owned xs: list[str]):
    pass
";

/// The values from outside that the closures below use, made in front of them.
const SETUP: &str = "xs = [1, 2]
rows = [[1], [2]]
others = [[3]]
grid = [[[1]]]
points = [Q([1])]
a = [\"a\"]
b = [\"b\"]
ns = [[1]]
ms = [[2]]
p = P([\"a\"], [[1]])
q = P([\"b\"], [[2]])
t = ([\"a\"], 1)
u = ([\"b\"], 2)
words = [[\"a\"]]
";

/// `f` makes the values, then a closure with this body, and calls it.
fn closure(body: &str) -> String {
    let mut source = format!("{OUTER}fn f(c: bool):\n");
    for line in SETUP.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source.push_str("    g = fn () -> unit:\n");
    for line in body.lines() {
        source.push_str(&format!("        {line}\n"));
    }
    source.push_str("    g()\n");
    source
}

/// The same with the closure inside another one.
fn nested(body: &str) -> String {
    let mut source = format!("{OUTER}fn f(c: bool):\n");
    for line in SETUP.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source.push_str("    g = fn () -> unit:\n        h = fn () -> unit:\n");
    for line in body.lines() {
        source.push_str(&format!("            {line}\n"));
    }
    source.push_str("        h()\n    g()\n");
    source
}

/// No message, and one function left out, for M10.
fn left_to_closures(source: &str) {
    let found = said(source);
    assert!(found.codes.is_empty(), "{:?} in\n{source}", found.messages);
    let modules: Vec<_> = found.left.iter().map(|(module, _)| *module).collect();
    assert_eq!(modules, ["M10"], "in\n{source}");
}

#[test]
fn a_change_of_a_value_from_outside_leaves_the_function_out() {
    let mut cases = Cases::default();
    for body in [
        "for r in rows:\n    r.append(1)",
        "for r in rows:\n    r[0] = 1",
        "for r in rows:\n    bump(r)",
        "_ = [r.append(1) for r in rows]",
        "for r in rows[0 to 2]:\n    r.append(1)",
        "for r in rows if c else others:\n    r.append(1)",
        "for r in p.rows:\n    r.append(1)",
        "for r in (p if c else q).rows:\n    r.append(1)",
        "for r in (p).rows:\n    r.append(1)",
        "for row in grid:\n    for r in row:\n        r.append(1)",
        "for s in points:\n    s.xs.append(1)",
        "xs[0 to 2][0] = 5",
        "xs[0 to 2][0 to 1][0] += 1",
        "rows[0 to 1][0].append(1)",
        "bump(rows[0 to 1][0])",
        "(ns if c else ms)[0].append(1)",
        "(ns if c else ms)[0 to 1][0].append(1)",
        "(p if c else q).xs.append(\"s\")",
        "(p if c else q).rows[0].append(1)",
        "bump((p if c else q).rows[0])",
    ] {
        cases.case(body, || left_to_closures(&closure(body)));
        cases.case(format!("{body}, two closures deep"), || {
            left_to_closures(&nested(body));
        });
    }
    cases.finish();
}

#[test]
fn a_take_of_a_value_from_outside_leaves_the_function_out() {
    let mut cases = Cases::default();
    for body in [
        "y = (a if c else b)",
        "eat(move (a if c else b))",
        "y = (p if c else q).xs",
        "y = (((p)).xs)",
        "y = (t if c else u)[0]",
        "eat(move (p if c else q).xs)",
    ] {
        cases.case(body, || left_to_closures(&closure(body)));
        cases.case(format!("{body}, two closures deep"), || {
            left_to_closures(&nested(body));
        });
    }
    cases.finish();
}

/// What is only lent can never be taken, also inside a closure. M4 says both that such a
/// closure is left out and that a captured value that is only lent gets M3107. Either is a
/// refusal to call it right.
#[test]
fn a_take_of_what_is_only_lent_is_never_called_right() {
    let mut cases = Cases::default();
    for body in [
        "y = words[0]",
        "y = words[0 to 1][0]",
        "y = words[0 to 1][0 to 1][0]",
        "for r in words:\n    y = r",
        "for r in words[0 to 1]:\n    y = r",
        "y = (words if c else [[\"z\"]])[0]",
        "y = (words[0] if c else a)",
        "for x in (p if c else q).xs:\n    y = x",
        "for x in (p).xs if c else q.xs:\n    y = x",
        "_ = [x for x in (p if c else q).xs]",
    ] {
        cases.case(body, || {
            let source = closure(body);
            let found = said(&source);
            let refused = !found.codes.is_empty()
                && found.codes.iter().all(|code| *code == "M3107")
                && found.left.is_empty();
            let left =
                found.codes.is_empty() && found.left.iter().map(|(module, _)| *module).eq(["M10"]);
            assert!(
                refused || left,
                "{:?} {:?} in\n{source}",
                found.messages,
                found.left
            );
        });
    }
    cases.finish();
}

#[test]
fn reading_a_value_from_outside_leaves_nothing_out() {
    let mut cases = Cases::default();
    for body in [
        "print(len(xs[0 to 1]))",
        "y = xs[0 to 1]",
        "for r in rows:\n    print(len(r))",
        "for r in rows[0 to 2]:\n    print(r[0])",
        "_ = [len(r) for r in rows[0 to 2]]",
        "for s in points:\n    print(len(s.xs))",
        "print(len(a if c else b))",
        "print(len((p if c else q).xs))",
        "y = (a if c else b).copy()",
        "for x in (p if c else q).xs:\n    print(x)",
    ] {
        cases.case(body, || {
            let source = closure(body);
            let found = said(&source);
            assert!(
                found.codes.is_empty() && found.left.is_empty(),
                "{:?} {:?} in\n{source}",
                found.messages,
                found.left
            );
        });
    }
    cases.finish();
}

/// `f` with a closure of these parameters and lines, which nothing calls.
fn own(params: &str, body: &str) -> String {
    let mut source = format!("{OUTER}fn f():\n    g = fn ({params}) -> unit:\n");
    for line in body.lines() {
        source.push_str(&format!("        {line}\n"));
    }
    source
}

#[test]
fn the_parameter_of_a_closure_follows_the_table() {
    let mut cases = Cases::default();
    for (params, body, code) in [
        ("s: list[list[str]]", "y = s[0 to 1][0]", "M3107"),
        ("c: bool, p: P, q: P", "y = (p if c else q).xs", "M3107"),
        ("p: P", "y = ((p).xs)", "M3107"),
        (
            "xs: list[list[int]]",
            "for r in xs:\n    r.append(1)",
            "M3106",
        ),
        (
            "xs: list[list[int]]",
            "for r in xs[0 to 1]:\n    r.append(1)",
            "M3106",
        ),
        ("xs: list[int]", "xs[0 to 1][0] = 1", "M3106"),
        ("s: slice[int]", "s[0] = 1", "M3106"),
        ("write s: slice[int]", "s[0] = 1", "M3106"),
    ] {
        cases.case(format!("{params}: {body}"), || {
            let source = own(params, body);
            let found = said(&source);
            assert!(found.left.is_empty(), "{:?} in\n{source}", found.left);
            assert!(
                !found.codes.is_empty() && found.codes.iter().all(|found| *found == code),
                "{:?} in\n{source}",
                found.messages
            );
        });
    }
    for (params, body) in [
        (
            "write xs: list[list[int]]",
            "for r in xs[0 to 1]:\n    r.append(1)",
        ),
        ("write xs: list[int]", "xs[0 to 1][0] = 1"),
        ("owned s: list[str]", "y = s"),
        ("s: slice[write int]", "s[0] = 1"),
    ] {
        cases.case(format!("{params}: {body}"), || {
            let source = own(params, body);
            let found = said(&source);
            assert!(
                found.codes.is_empty() && found.left.is_empty(),
                "{:?} {:?} in\n{source}",
                found.messages,
                found.left
            );
        });
    }
    cases.finish();
}

const SINK: &str = "fn sink(x: list[str]):
    defer print(len(x))
";

/// `sink` is left out, and `f` too when `along`. Neither has a message.
fn answers(found: &Said, source: &str, along: bool) -> Option<String> {
    let header = source[..source.rfind("fn f(").expect("f")]
        .matches('\n')
        .count()
        + 1;
    let of_sink = found.left.iter().filter(|(_, line)| *line < header).count();
    let of_f = found
        .left
        .iter()
        .filter(|(_, line)| *line >= header)
        .count();
    (!found.codes.is_empty() || of_sink != 1 || of_f != usize::from(along)).then(|| {
        format!(
            "expected {} left out, found {:?} and left out {:?}",
            if along { "sink and f" } else { "sink" },
            found.codes,
            found.left
        )
    })
}

#[test]
fn a_caller_is_left_out_for_every_origin_that_is_not_fresh() {
    let declared = format!("{DECLARED}{SINK}");
    let mut wrong = Wrong::default();
    for origin in ORIGINS {
        for way in WAYS.into_iter().filter(|way| !way.matches()) {
            // What `move` gives up is gone whatever `sink` does with it: either answer.
            if !origin.spent.is_empty() && way.arms(origin.held).iter().all(|&h| h == Held::Nobody)
            {
                continue;
            }
            let value = way.write(origin.e, ".xs");
            let lines = inside(origin, way, "", &format!("sink({value})"));
            let source = behind(&declared, origins::ALWAYS, origin.params, "", &lines);
            let along = way
                .arms(origin.held)
                .iter()
                .any(|&held| held != Held::Nobody);
            wrong.tried += 1;
            if let Some(said) = answers(&said(&source), &source, along) {
                wrong.add(format!("{} | {way:?}: {said}", origin.name), &source);
            }
        }
    }
    for clause in CLAUSES {
        for way in [Way::Plain, Way::Paren, Way::Same, Way::Whole] {
            let value = way.write("r", ".xs");
            let mut lines = vec![clause.setup.to_owned()];
            lines.push(format!("_ = [sink({value}) {}]", clause.clause));
            let source = behind(&declared, origins::ALWAYS, clause.params, "", &lines);
            wrong.tried += 1;
            if let Some(said) = answers(&said(&source), &source, clause.held != Held::Nobody) {
                wrong.add(format!("{} | {way:?}: {said}", clause.name), &source);
            }
        }
    }
    wrong.finish(450);
}

#[test]
fn the_reported_callers_are_left_out() {
    let mut cases = Cases::default();
    for (lines, along) in [
        ("sink(load()[0])", true),
        ("a = \"a\"\nb = \"b\"\nkeep(max(a, b))", true),
        ("p = P(\"a\")\nq = P(\"b\")\nkeep((p if c else q).n)", true),
        ("p = P(\"a\")\nkeep((p).n)", true),
        ("keep(load()[0][0])", true),
        ("keep(\"a\")", false),
    ] {
        cases.case(lines, || {
            let declared = format!(
                "record P:\n    n: str\nfn load() -> list[list[str]]:\n    return load()\n{SINK}fn keep(x: str):\n    defer print(x)\n"
            );
            let lines: Vec<_> = lines.lines().map(str::to_owned).collect();
            let source = behind(&declared, "c: bool", "", "", &lines);
            let found = said(&source);
            assert!(found.codes.is_empty(), "{:?} in\n{source}", found.messages);
            let header = source[..source.rfind("fn f(").unwrap()]
                .matches('\n')
                .count()
                + 1;
            let of_f = found.left.iter().filter(|(_, line)| *line >= header).count();
            assert_eq!(of_f, usize::from(along), "{:?} in\n{source}", found.left);
        });
    }
    cases.finish();
}
