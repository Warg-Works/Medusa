//! M4.11.2: what is changed is judged by where it comes from. Each origin and way of writing
//! of M4.11.1 is crossed with each use that changes, also through one and two slices. The
//! right answer is whether the origin may be changed.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod origins;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use origins::{
    CHANGES, Change, ORIGINS, Origin, SLICES, Way, Wrong, function, inside, said, syntax,
};
use ownership::{answer, passes, report};
use report::Source;
use std::collections::BTreeSet;

const WRITTEN: [Way; 7] = [
    Way::Plain,
    Way::Paren,
    Way::Twice,
    Way::Same,
    Way::Local,
    Way::Fresh,
    Way::Whole,
];

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// A local and a fresh value may always be changed, so the origin decides.
fn expected(origin: &Origin) -> BTreeSet<&'static str> {
    if origin.changes {
        BTreeSet::new()
    } else {
        BTreeSet::from(["M3106"])
    }
}

fn cross(wrong: &mut Wrong, origin: &Origin, change: &Change, slices: &str, way: Way) {
    let value = way.write(origin.e, change.end);
    let body = change.lines.replace('~', slices).replace('@', &value);
    let mut lines = inside(origin, way, "", &body);
    // The exit of this line is the end of the function, behind the loops.
    lines.push("return".to_owned());
    let source = function(origin.params, "", &lines);
    let what = format!(
        "{} | {} | {way:?}",
        origin.name,
        change.lines.replace('~', slices).replace('\n', " ")
    );
    let refused = syntax(&source);
    if !refused.is_empty() {
        // The syntax refuses to store behind parentheses: a conditional, what a call or
        // `move` gives, and any other expression in them.
        assert!(
            change.stores
                && refused.iter().all(|code| *code == "M1016")
                && (way != Way::Plain || origin.e.contains('(')),
            "{what}: {refused:?} in\n{source}"
        );
        return;
    }
    wrong.tried += 1;
    let found = said(&source);
    let codes = expected(origin);
    if found.code_set() != codes || !found.left.is_empty() {
        wrong.add(
            format!(
                "{what}: expected {codes:?}, found {:?} left out {:?}",
                found.codes, found.left
            ),
            &source,
        );
        return;
    }
    if !codes.is_empty() {
        return;
    }
    // At the end of the function: the variables of the loops are gone by then.
    let mut listed = names(origin.listed);
    let mut tracked = listed.clone();
    tracked.extend(names(origin.never));
    tracked.extend(names(origin.spent));
    tracked.insert("other".to_owned());
    if way.beside() {
        listed.extend(names(origin.spent));
    }
    if way.needs_other() && origin.head.is_empty() {
        listed.insert("other".to_owned());
    }
    if !origin.head.is_empty() {
        listed.remove("r");
    }
    let last: BTreeSet<_> = found
        .exits
        .last()
        .into_iter()
        .flatten()
        .map(|(place, _)| origins::root(place).to_owned())
        .filter(|name| tracked.contains(name))
        .collect();
    if last != listed {
        wrong.add(
            format!("{what}: the end lists {last:?}, not {listed:?}"),
            &source,
        );
    }
}

#[test]
fn a_change_needs_an_origin_that_may_be_changed() {
    let mut wrong = Wrong::default();
    for origin in ORIGINS {
        for change in &CHANGES {
            for slices in SLICES {
                if !slices.is_empty() && !change.sliced {
                    continue;
                }
                for way in WRITTEN {
                    cross(&mut wrong, origin, change, slices, way);
                }
            }
        }
    }
    wrong.finish(9000);
}

const DECLARED: &str = "record V:
    x: int
record S:
    s: slice[int]
fn head(xs: slice[list[int]]) -> slice[list[int]]:
    return head(xs)
fn fields() -> S:
    return fields()
fn bump(write xs: list[int]):
    xs.append(1)
";

fn program(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// One M3106, at a place on the last line, equal in text and JSON.
fn refused(params: &str, lines: &str) -> serde_json::Value {
    let source = program(params, lines);
    let (plain, mut values) = report(&source, 1);
    let value = values.pop().unwrap();
    assert_eq!(value["code"], "M3106", "{plain}\nin\n{source}");
    let line = source.lines().count();
    assert_eq!(
        value["span"]["start"]["line"], line,
        "{plain}\nin\n{source}"
    );
    value
}

#[test]
fn the_reported_changes_through_a_slice_are_refused() {
    let mut cases = Cases::default();
    for (params, lines) in [
        ("xs: list[int]", "xs[0 to 2][0] = 5"),
        ("rows: list[list[int]]", "rows[0 to 2][0].append(1)"),
        (
            "rows: list[list[int]]",
            "for row in rows[0 to 2]:\n    row.append(1)",
        ),
        ("rows: list[list[int]]", "bump(rows[0 to 1][0])"),
        ("rows: list[V]", "rows[0 to 1][0].x = 1"),
        ("read ks: list[int]", "ks[0 to 1][0] += 1"),
        ("*xs: int", "xs[0 to 1][0] = 1"),
        ("s: slice[int]", "s[0 to 1][0] = 1"),
        (
            "rows: list[list[int]]",
            "for row in rows:\n    row[0 to 1][0] = 2",
        ),
    ] {
        cases.case(format!("{params}: {lines}"), || {
            refused(params, lines);
        });
    }
    cases.case("both arms through a slice", || {
        let source = program(
            "c: bool, a: list[list[int]], b: list[list[int]]",
            "(a if c else b)[0 to 2][0].append(1)",
        );
        let (messages, left) = answer(&source);
        assert!(left.is_empty(), "{left:?}");
        assert!(
            !messages.is_empty() && messages.iter().all(|(code, ..)| *code == "M3106"),
            "{messages:?} in\n{source}"
        );
        report(&source, messages.len());
    });
    cases.finish();
}

#[test]
fn a_written_view_type_decides() {
    let mut cases = Cases::default();
    for word in ["", "read ", "write ", "owned ", "copy "] {
        cases.case(format!("{word}s: slice[int]"), || {
            refused(&format!("{word}s: slice[int]"), "s[0] = 1");
        });
    }
    for (params, lines) in [
        ("", "v = fields()\nv.s[0] = 1"),
        ("a: slice[int]", "ss = [a]\nfor s in ss:\n    s[0] = 1"),
        ("xs: slice[list[int]]", "head(xs)[0].append(1)"),
        ("read s: slice[write int]", "s[0] = 1"),
        ("t: tuple[slice[write int], int]", "t[0][0] = 1"),
    ] {
        cases.case(format!("{params}: {lines}"), || {
            refused(params, lines);
        });
    }
    for params in [
        "s: slice[write int]",
        "write s: slice[write int]",
        "owned s: slice[write int]",
    ] {
        cases.case(params, || passes(&program(params, "s[0] = 1\ns[0] += 1")));
    }
    // A local that holds a writable view follows its type. One that holds a view that only
    // reads waits for M29, which gives a local its access.
    cases.case("a local of a writable view", || {
        passes(&program("owned s: slice[write int]", "w = s\nw[0] = 1"));
    });
    for lines in [
        "xs = [1, 2]\nv = xs[0 to 2]\nv[0] = 5",
        "xs = [[1], [2]]\nv = xs[0 to 2]\nv[0].append(5)",
        "xs = [1, 2]\nv = xs[0 to 2]\nv[0 to 1][0] += 5",
    ] {
        cases.case(lines, || {
            let source = program("", lines);
            let file = Source::new("main.dusa", source.as_str());
            let parsed = syntax::parse(&file);
            let checked = check::check(&file, &parsed);
            let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
            let modules: Vec<_> = checked.left_out().iter().map(|p| p.module).collect();
            assert!(codes.is_empty(), "{codes:?} in\n{source}");
            assert_eq!(modules, ["M29"], "in\n{source}");
        });
    }
    // A slice that the expression forms grants nothing: a local and an owned list allow both.
    cases.case("a local list", || {
        passes(&program(
            "owned ys: list[int]",
            "xs = [1, 2]\nxs[0 to 2][0] = 5\nys[0 to 1][0] += 1\nprint(xs)",
        ));
    });
    cases.finish();
}

/// The kinds of the accesses of `f` whose place begins with this name.
fn kinds(source: &str, name: &str) -> Vec<&'static str> {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    assert!(
        checked.diagnostics.is_empty() && checked.left_out().is_empty(),
        "not accepted:\n{source}"
    );
    let from = source.find("fn f(").unwrap() as u32;
    checked
        .accesses()
        .into_iter()
        .filter(|access| access.range.start >= from)
        .filter(|access| origins::root(&access.place.to_string()) == name)
        .map(|access| access.kind)
        .collect()
}

#[test]
fn a_store_through_a_slice_is_an_access_behind_the_read_of_the_source() {
    let mut cases = Cases::default();
    for lines in ["xs[0 to 2][0] = 5", "xs[0 to 2][0 to 1][0] = 5"] {
        cases.case(lines, || {
            let source = program("write xs: list[int]", lines);
            let found = kinds(&source, "xs");
            assert!(
                found.len() >= 2 && found[0] == "read" && found.last() == Some(&"change"),
                "{found:?} in\n{source}"
            );
        });
    }
    cases.finish();
}

/// The places that each exit of `f` lists.
fn exits(source: &str) -> Vec<Vec<(String, &'static str)>> {
    let found = said(source);
    assert!(
        found.codes.is_empty() && found.left.is_empty(),
        "{:?} {:?} in\n{source}",
        found.messages,
        found.left
    );
    found.exits
}

#[test]
fn a_store_through_a_slice_lists_the_value_that_it_replaces() {
    let mut cases = Cases::default();
    for (params, setup, name) in [
        ("", "xs = [\"a\"]\n", "xs"),
        ("write xs: list[str]", "", "xs"),
        ("s: slice[write str]", "", "s"),
    ] {
        cases.case(format!("{params} {setup}"), || {
            let store = |target: &str| {
                let source = program(params, &format!("{setup}{target} = \"b\""));
                exits(&source)
            };
            let direct = store(&format!("{name}[0]"));
            let replaced = format!("{name}[_]");
            assert!(
                direct.iter().flatten().any(|(place, _)| *place == replaced),
                "{direct:?}"
            );
            assert_eq!(store(&format!("{name}[0 to 1][0]")), direct);
            assert_eq!(store(&format!("{name}[0 to 1][0 to 1][0]")), direct);
        });
    }
    cases.finish();
}
