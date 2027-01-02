//! M4.8.2: a slice reads what it is cut from. The source is not taken, so it stays usable
//! and stays in the clean-up.
//! @spec FR-11, FR-12, NFR-2
mod every;
mod ownership;
mod semantics;
mod support;

use every::Cases;
use ownership::{passes, report, span};
use report::Source;

const DECLARED: &str = "record P:
    xs: list[int]
fn eat(owned s: slice[int]):
    pass
fn load() -> list[int]:
    return [1, 2]
";

fn program(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// Each source of a slice: the lines that make it, the expression, its place and its owner.
const SOURCES: [(&str, &str, &str, &str); 6] = [
    ("xs = [1, 2]", "xs", "xs", "xs"),
    ("t = ([1, 2], \"x\")", "t[0]", "t[0]", "t"),
    ("p = P([1, 2])", "p.xs", "p.xs", "p"),
    ("a = [[1, 2]]", "a[0]", "a[_]", "a"),
    ("s = [1, 2]\nw = s[0 to 2]", "w", "w", "s"),
    ("r = [1, 2]", "r", "r", "r"),
];

/// The place and kind of each access of `f` that names this place.
fn accesses_of(source: &str, place: &str) -> Vec<&'static str> {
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
    assert!(checked.left_out().is_empty(), "left out in\n{source}");
    let from = source.find("fn f(").unwrap() as u32;
    checked
        .accesses()
        .into_iter()
        .filter(|a| a.range.start >= from)
        .filter(|a| {
            let found = a.place.to_string();
            // An element may be named by its index or as any element.
            found == place || (place == "a[_]" && found == "a[0]")
        })
        .map(|a| a.kind)
        .collect()
}

/// The places that the end of `f` lists.
fn left_at_end(source: &str) -> Vec<String> {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    assert!(checked.diagnostics.is_empty(), "messages in\n{source}");
    let from = source.find("fn f(").unwrap() as u32;
    let last = checked
        .exits()
        .into_iter()
        .filter(|exit| exit.range.start >= from)
        .max_by_key(|exit| exit.range.start)
        .expect("an exit");
    last.owners
        .into_iter()
        .map(|(_, place, _)| place.to_string())
        .collect()
}

#[test]
fn a_slice_reads_its_source_and_leaves_it() {
    let mut cases = Cases::default();
    for (setup, expression, place, owner) in SOURCES {
        let source = program(
            "",
            &format!(
                "{setup}\nv = {expression}[0 to 1]\nprint(len(v))\nprint(len({expression}))\nprint(len({owner}.copy()))"
            ),
        );
        // A tuple and a record have no `copy` of their own here, so they are only read.
        let source = if owner == "t" || owner == "p" {
            program(
                "",
                &format!(
                    "{setup}\nv = {expression}[0 to 1]\nprint(len(v))\nprint(len({expression}))"
                ),
            )
        } else {
            source
        };
        cases.case(format!("{expression} stays usable"), || passes(&source));
        cases.case(format!("{expression} is read"), || {
            let source = program("", &format!("{setup}\nv = {expression}[0 to 1]"));
            let found = accesses_of(&source, place);
            assert!(
                found.last() == Some(&"read") && !found.contains(&"move"),
                "{found:?} of {place} in\n{source}"
            );
        });
        cases.case(format!("{expression} stays in the clean-up"), || {
            let source = program("", &format!("{setup}\nv = {expression}[0 to 1]"));
            let left = left_at_end(&source);
            assert!(
                left.iter().any(|found| found == owner),
                "{left:?} in\n{source}"
            );
        });
    }
    cases.finish();
}

#[test]
fn a_slice_of_a_slice_a_result_and_a_loop_variable_reads() {
    let mut cases = Cases::default();
    for lines in [
        "xs = [1, 2]\nv = xs[0 to 2][0 to 1]\nprint(len(v))\nprint(xs)",
        "t = ([1, 2], \"x\")\nv = t[0][0 to 2][0 to 1]\nprint(len(v))\nprint(t[0])",
        "v = load()[0 to 1]\nprint(len(v))",
        "a = [[1, 2]]\nfor row in a:\n    v = row[0 to 1]\n    print(len(v))\n    print(row)\nprint(a)",
        "a = [[1, 2]]\nfor row in move a:\n    v = row[0 to 1]\n    print(len(v))\n    print(row)",
        "xs = [1, 2]\nfor i in 0 to 2:\n    v = xs[0 to 1]\n    print(len(v))\nprint(xs)",
    ] {
        cases.case(lines, || passes(&program("", lines)));
    }
    cases.finish();
}

#[test]
fn a_slice_is_stored_returned_and_handed_over_without_its_source() {
    let mut cases = Cases::default();
    for lines in [
        "xs = [1, 2]\nall = [xs[0 to 1]]\nprint(len(all))\nprint(xs)",
        "xs = [1, 2]\nall: list[slice[int]] = []\nall.append(xs[0 to 1])\nprint(xs)",
        "xs = [1, 2]\nd: dict[str, slice[int]] = {}\nd[\"k\"] = xs[0 to 1]\nprint(xs)",
        "xs = [1, 2]\npair = (xs[0 to 1], 1)\nprint(pair[1])\nprint(xs)",
        "xs = [1, 2]\neat(xs[0 to 1])\nprint(xs)",
        "xs = [1, 2]\neat(move xs[0 to 1])\nprint(xs)",
        "t = ([1, 2], \"x\")\neat(t[0][0 to 1])\nprint(t[0])",
        "p = P([1, 2])\neat(p.xs[0 to 1])\nprint(p.xs)",
    ] {
        cases.case(lines, || passes(&program("", lines)));
    }
    for returned in ["xs[0 to 1]", "xs[0 to 2][0 to 1]"] {
        cases.case(format!("return {returned}"), || {
            passes(&format!(
                "fn f(xs: list[int]) -> slice[int]:\n    return {returned}\n"
            ));
        });
    }
    cases.finish();
}

/// The access that the parameter `a` of `f` gets.
fn access(source: &str) -> Option<&'static str> {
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
    let at = source.find("fn f(").unwrap() + "fn f(".len();
    let at = at + source[at..].find("a:").unwrap();
    checked.parameter_access(at as u32)
}

#[test]
fn a_parameter_that_is_sliced_keeps_its_access() {
    let mut cases = Cases::default();
    for (word, ty) in [
        ("", "list[int]"),
        ("read ", "list[int]"),
        ("write ", "list[int]"),
        ("owned ", "list[int]"),
        ("", "slice[int]"),
        ("read ", "slice[int]"),
        ("copy ", "slice[int]"),
        ("owned ", "slice[int]"),
    ] {
        cases.case(format!("{word}a: {ty}"), || {
            passes(&program(
                &format!("{word}a: {ty}"),
                "v = a[0 to 1]\nprint(len(v))\nprint(len(a))",
            ));
        });
    }
    for body in [
        "v = a[0 to 1]",
        "all = [a[0 to 1]]",
        "eat(a[0 to 1])",
        "v = a[0 to 1]\nw = v[0 to 1]",
    ] {
        cases.case(format!("{body} reads a list"), || {
            let source = program("a: list[int]", body);
            assert_eq!(access(&source), Some("read"), "{source}");
        });
    }
    cases.case("a returned view does not make it owned", || {
        let source = "fn f(a: list[int]) -> slice[int]:\n    return a[0 to 1]\n";
        assert_eq!(access(source), Some("read"), "{source}");
    });
    cases.finish();
}

#[test]
fn a_source_without_a_value_is_refused_like_any_read() {
    let mut cases = Cases::default();
    for (lines, code, words) in [
        (
            "xs = [1]\nys = xs\nv = «xs»[0 to 1]",
            "M3101",
            "Cannot use xs after it was moved",
        ),
        (
            "xs: list[int]\nv = «xs»[0 to 1]",
            "M3105",
            "Cannot read xs before it has a value",
        ),
        (
            "t = ([1], \"x\")\nq = t[0]\nv = «t[0]»[0 to 1]",
            "M3101",
            "",
        ),
        (
            "xs = [1]\nys = xs\nv = [«xs»[0 to 1]]",
            "M3101",
            "Cannot use xs after it was moved",
        ),
    ] {
        cases.case(lines, || {
            let program = ownership::marked(&program("", lines));
            let (plain, values) = report(&program.source, 1);
            assert_eq!(values[0]["code"], code, "{plain}\nin\n{}", program.source);
            // At the source, or at the whole slice of it.
            let mark = program.primary[0].clone();
            let whole = mark.end + program.source[mark.end..].find(']').unwrap() + 1;
            let found = span(&values[0]["span"]);
            assert!(
                found.start == mark.start && (found.end == mark.end || found.end == whole),
                "{plain}\nin\n{}",
                program.source
            );
            if !words.is_empty() {
                assert_eq!(values[0]["message"], words, "{plain}");
            }
        });
    }
    cases.finish();
}

#[test]
fn a_read_only_view_is_copied_and_a_writable_one_moves() {
    let mut cases = Cases::default();
    cases.case("a local view is copied", || {
        passes(&program(
            "",
            "xs = [1, 2]\nv = xs[0 to 2]\nw = v\nprint(len(v))\nprint(len(w))",
        ));
        passes(&program(
            "",
            "xs = [1, 2]\nv = xs[0 to 2]\nall = [v]\nw = (v, 1)\neat(v)\nprint(len(v))",
        ));
    });
    cases.case("a view parameter is copied", || {
        let source =
            "fn f(a: slice[int]):\n    w = a\n    v = a\n    print(len(v))\n    print(len(a))\n";
        assert_eq!(access(source), Some("copy"), "{source}");
    });
    cases.case("a writable view moves", || {
        let program =
            ownership::marked("fn f(owned a: slice[write int]):\n    w = a\n    print(len(«a»))\n");
        let (plain, values) = report(&program.source, 1);
        assert_eq!(values[0]["code"], "M3101", "{plain}");
        assert_eq!(span(&values[0]["span"]), program.primary[0], "{plain}");
        let source = "fn f(a: slice[write int]):\n    w = a\n";
        assert_eq!(access(source), Some("owned"), "{source}");
    });
    cases.finish();
}

#[test]
fn a_loop_over_a_writable_view_may_change_each_row() {
    let mut cases = Cases::default();
    const WRITABLE: &str = "a: slice[write list[int]]";
    cases.case("as the index does", || {
        passes(&program(WRITABLE, "for row in a:\n    row.append(1)"));
        passes(&program(WRITABLE, "for row in a:\n    row[0] = 1"));
        passes(&program(WRITABLE, "a[0].append(1)"));
    });
    cases.case("a view of rows that only read refuses both", || {
        for (lines, message) in [
            (
                "for row in a:\n    row.append(1)",
                "Cannot change a through row",
            ),
            ("a[0].append(1)", "Cannot change parameter a"),
        ] {
            let source = program("a: slice[list[int]]", lines);
            let (plain, values) = report(&source, 1);
            assert_eq!(values[0]["code"], "M3106", "{plain}\nin\n{source}");
            assert_eq!(values[0]["message"], message, "{plain}");
        }
    });
    cases.finish();
}
