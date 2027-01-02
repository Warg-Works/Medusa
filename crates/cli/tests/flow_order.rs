//! M4.2.1: the graph says what happens in which order.
//! The variable of a `for`, the identity of a variable and the end of a scope show only in
//! `accesses()` and `exits()`: `accesses.rs` and `exit_values.rs` hold them.
//! @spec FR-11

use report::Source;

/// An operation of the graph: its source and its kind, in graph order.
fn operations(source: &str) -> Vec<(usize, usize, &'static str)> {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {source}");
    let checked = check::check(&file, &parsed);
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.is_empty(), "{codes:?} in\n{source}");
    checked
        .operations()
        .into_iter()
        .map(|o| (o.range.start as usize, o.range.end as usize, o.kind))
        .collect()
}

fn count(source: &str, text: &str, kind: &str) -> usize {
    operations(source)
        .iter()
        .filter(|(start, end, found)| *found == kind && &source[*start..*end] == text)
        .count()
}

#[test]
fn an_assignment_reads_no_old_element() {
    for (params, line, target) in [
        ("write xs: list[str]", "xs[0] = \"a\"", "xs[0]"),
        ("write xs: list[str], i: int", "xs[i] = \"a\"", "xs[i]"),
        ("write m: dict[str, str]", "m[\"a\"] = \"b\"", "m[\"a\"]"),
        ("write g: list[list[int]]", "g[0][1] = 2", "g[0][1]"),
        ("write xs: list[int]", "xs[0], xs[1] = 1, 2", "xs[0]"),
        ("write xs: list[int]", "xs[0], xs[1] = 1, 2", "xs[1]"),
        ("write t: tuple[int, int]", "t[0] = 2", "t[0]"),
        (
            "write ms: list[dict[str, int]]",
            "ms[0][\"a\"] = 2",
            "ms[0][\"a\"]",
        ),
    ] {
        let source = format!("fn f({params}):\n    {line}\n");
        assert_eq!(count(&source, target, "evaluate"), 0, "{source}");
        assert_eq!(count(&source, target, "write"), 1, "{source}");
    }
}

#[test]
fn an_update_still_reads_the_old_element() {
    for (params, line, target) in [
        ("write xs: list[int]", "xs[0] += 1", "xs[0]"),
        ("write m: dict[str, int]", "m[\"a\"] += 1", "m[\"a\"]"),
        ("write g: list[list[int]]", "g[0][1] *= 2", "g[0][1]"),
    ] {
        let source = format!("fn f({params}):\n    {line}\n");
        assert_eq!(count(&source, target, "evaluate"), 1, "{source}");
    }
}

#[test]
fn an_assignment_to_an_element_keeps_its_check_of_the_index() {
    let source = "fn f(write xs: list[int], i: int):\n    xs[i] = 1\n";
    assert_eq!(count(source, "[i]", "guard"), 1, "{source}");
}

/// Every operation inside the «closure» comes behind all that stands before its statement
/// and in front of all that stands behind the closure.
fn stands_where_it_is_written(marked: &str) {
    let mut source = String::new();
    let mut marks = Vec::new();
    for c in marked.chars() {
        match c {
            '«' | '»' => marks.push(source.len()),
            _ => source.push(c),
        }
    }
    let (start, end) = (marks[0], marks[1]);
    let found = operations(&source);
    let inside = |at: usize| at >= start && at < end;
    let places: Vec<_> = found
        .iter()
        .enumerate()
        .filter(|(_, (from, ..))| inside(*from))
        .map(|(index, _)| index)
        .collect();
    assert!(!places.is_empty(), "{source}");
    let (first, last) = (places[0], places[places.len() - 1]);
    for (index, (from, to, kind)) in found.iter().enumerate() {
        let what = || {
            format!(
                "{kind} of {:?} at {index} in\n{source}\n{found:?}",
                &source[*from..*to]
            )
        };
        if inside(*from) {
            continue;
        }
        // The statement that holds the closure declares its name behind it.
        let line = source[..start].rfind('\n').unwrap() + 1;
        if *from >= line && *from < start {
            assert!(index > last, "{}", what());
        } else if *from < start {
            assert!(index < first, "{}", what());
        } else {
            assert!(index > last, "{}", what());
        }
    }
    assert_eq!(
        last - first + 1,
        places.len(),
        "split closure in\n{source}\n{found:?}"
    );
}

#[test]
fn a_closure_stands_in_the_block_where_it_is_written() {
    for marked in [
        "fn f(a: str):\n    b = «fn (x: int) -> int:\n        y = x\n        return y\n»    _ = b\n",
        "fn f(a: str):\n    n = 1\n    b = «fn (x: int) -> int:\n        return x\n»    _ = b\n    _ = n\n",
        "fn f(c: bool):\n    n = 1\n    if c:\n        b = «fn (x: int) -> int:\n            return x\n»        _ = b\n    _ = n\n",
        "fn f(c: bool):\n    while c:\n        m = 2\n        b = «fn (x: int) -> int:\n            return x\n»        _ = b\n",
        "fn f(c: bool):\n    b = «fn (x: int) -> int:\n        d = fn (z: int) -> int:\n            return z\n        return d(x)\n»    _ = b\n",
    ] {
        stands_where_it_is_written(marked);
    }
}
