//! M4.6.1: each exit knows what it has to clean up (3.12).
//! Also the end of each scope in the graph (M4.2.1).
//! @spec FR-11

use report::Source;

/// One exit that has something to clean up: where it is and its owners in order.
struct Leaves {
    at: std::ops::Range<usize>,
    owners: Vec<(usize, String, &'static str)>,
}

/// The exits of a program without a message whose owners are not empty, in source order.
fn exits(source: &str) -> Vec<Leaves> {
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
    let mut found: Vec<_> = checked
        .exits()
        .into_iter()
        .filter(|exit| !exit.owners.is_empty())
        .map(|exit| Leaves {
            at: exit.range.start as usize..exit.range.end as usize,
            owners: exit
                .owners
                .into_iter()
                .map(|(declared, place, state)| (declared.start as usize, place.to_string(), state))
                .collect(),
        })
        .collect();
    found.sort_by_key(|exit| (exit.at.start, exit.at.end));
    found
}

/// Where an exit stands.
enum At {
    /// The `return`, `break`, `continue` or assignment that begins with this text.
    Jump(&'static str),
    /// The end of the suite whose last line begins with this text.
    End(&'static str),
}
use At::{End, Jump};

/// Each exit with owners, as where it stands and `name` or `name?` for a maybe, in order.
fn leaves(source: &str, expected: &[(At, &[&str])]) {
    let found = exits(source);
    let said = || {
        found
            .iter()
            .map(|exit| (&source[exit.at.clone()], &exit.owners))
            .collect::<Vec<_>>()
    };
    assert_eq!(found.len(), expected.len(), "{:?} in\n{source}", said());
    let mut left: Vec<&Leaves> = found.iter().collect();
    for (at, owners) in expected {
        let words: Vec<String> = owners.iter().map(|o| (*o).to_owned()).collect();
        let fits = |exit: &Leaves| {
            let named: Vec<String> = exit
                .owners
                .iter()
                .map(|(_, place, state)| {
                    assert!(["live", "maybe"].contains(state), "{state}");
                    format!("{place}{}", if *state == "maybe" { "?" } else { "" })
                })
                .collect();
            named == words
        };
        let index = left
            .iter()
            .position(|exit| {
                let there = match at {
                    Jump(text) => source[exit.at.start..].starts_with(text),
                    End(text) => {
                        let first = source.find(text).expect(text);
                        let named = first + text.len() - text.trim_start().len();
                        let start = source[..named].rfind('\n').map_or(0, |at| at + 1);
                        let indent =
                            source[start..].len() - source[start..].trim_start_matches(' ').len();
                        let line = start + indent;
                        // Behind the start of the last line and in front of the next code that is
                        // indented less.
                        let mut end = source.len();
                        let mut at = start;
                        for part in source[start..].split_inclusive('\n') {
                            let spaces = part.len() - part.trim_start_matches(' ').len();
                            if at > start && !part.trim().is_empty() && spaces < indent {
                                end = at + spaces;
                                break;
                            }
                            at += part.len();
                        }
                        exit.at.start >= line
                            && exit.at.start <= end
                            && !["return", "break", "continue"]
                                .iter()
                                .any(|jump| source[exit.at.start..].starts_with(jump))
                    }
                };
                there && fits(exit)
            })
            .unwrap_or_else(|| panic!("no exit with {words:?}: {:?} in\n{source}", said()));
        left.remove(index);
    }
    // Each owner points at the name in its declaration.
    for exit in &found {
        for (declared, place, _) in &exit.owners {
            let name = place.split(['.', '[']).next().unwrap();
            assert!(
                source[*declared..].starts_with(name),
                "{name} is not declared at {declared} in\n{source}"
            );
        }
    }
}

const DECLARED: &str =
    "record P:\n    a: str\n    n: int\n    b: str\nfn eat(owned x: str):\n    pass\n";

#[test]
fn the_values_of_a_function_end_in_reverse_order() {
    leaves(
        "fn f():\n    a = \"a\"\n    n = 1\n    b = [1]\n    print(n)\n",
        &[(End("    print(n)"), &["b", "a"])],
    );
    // The order of initialization counts, not of declaration.
    leaves(
        "fn f():\n    a: str\n    b: str\n    b = \"b\"\n    a = \"a\"\n    print(a)\n",
        &[(End("    print(a)"), &["a", "b"])],
    );
    leaves(
        "fn f(owned p: str, q: str, write r: str, copy n: int, owned s: str):\n    print(q)\n",
        &[(End("    print(q)"), &["s", "p"])],
    );
}

#[test]
fn a_return_a_break_and_a_continue_list_what_they_leave() {
    leaves(
        "fn f(c: bool):\n    a = \"a\"\n    if c:\n        b = \"b\"\n        return\n    print(a)\n",
        &[(Jump("return"), &["b", "a"]), (End("    print(a)"), &["a"])],
    );
    leaves(
        "fn f(c: bool):\n    a = \"a\"\n    for i in 0 to 3:\n        b = \"b\"\n        if c:\n            continue\n        d = \"d\"\n        if not c:\n            break\n        print(a)\n    print(a)\n",
        &[
            (Jump("continue"), &["b"]),
            (Jump("break"), &["d", "b"]),
            (End("        print(a)"), &["d", "b"]),
            (End("\n    print(a)"), &["a"]),
        ],
    );
    // A block ends its own values.
    leaves(
        "fn f(c: bool):\n    if c:\n        a = \"a\"\n        print(a)\n    print(c)\n",
        &[(End("        print(a)"), &["a"])],
    );
}

#[test]
fn what_is_moved_missing_or_copyable_is_not_listed() {
    leaves(
        "fn f():\n    a = \"a\"\n    b = a\n    n = 1\n    t = (1, True)\n    x: str\n    print(b)\n",
        &[(End("    print(b)"), &["b"])],
    );
    // What a `return` takes goes to the caller.
    leaves(
        "fn f() -> str:\n    a = \"a\"\n    b = \"b\"\n    return a\n",
        &[(Jump("return"), &["b"])],
    );
    leaves("fn f() -> int:\n    n = 1\n    return n\n", &[]);
}

#[test]
fn a_value_of_some_paths_is_maybe() {
    leaves(
        "fn f(c: bool):\n    a = \"a\"\n    b: str\n    if c:\n        d = a\n    else:\n        b = \"b\"\n    print(c)\n",
        &[
            (End("        d = a"), &["d"]),
            (End("    print(c)"), &["b?", "a?"]),
        ],
    );
}

#[test]
fn a_value_with_a_missing_part_lists_what_is_left() {
    leaves(
        &format!(
            "{DECLARED}fn f():\n    p = P(\"a\", 1, \"b\")\n    eat(move p.a)\n    print(p.n)\n"
        ),
        &[(End("    pass"), &["x"]), (End("    print(p.n)"), &["p.b"])],
    );
    // The parts that are left, in reverse order of the fields.
    leaves(
        "record T:\n    a: str\n    b: str\n    c: str\nfn f():\n    t = T(\"a\", \"b\", \"c\")\n    d = t.b\n    print(d)\n",
        &[(End("    print(d)"), &["d", "t.c", "t.a"])],
    );
    leaves(
        "fn f():\n    t = (\"a\", \"b\", 1)\n    d = t[0]\n    print(d)\n",
        &[(End("    print(d)"), &["d", "t[1]"])],
    );
}

#[test]
fn an_assignment_ends_the_value_that_it_replaces() {
    leaves(
        "fn f():\n    a = \"a\"\n    a = a + \"b\"\n    print(a)\n",
        &[(Jump("a = a + "), &["a"]), (End("    print(a)"), &["a"])],
    );
    // A value that was moved out of the place is not ended again.
    leaves(
        "fn f():\n    a = \"a\"\n    b = a\n    a = \"c\"\n    print(b)\n",
        &[(End("    print(b)"), &["a", "b"])],
    );
    leaves(
        "fn f(c: bool):\n    a: str\n    if c:\n        a = \"a\"\n    a = \"b\"\n    print(a)\n",
        &[(Jump("a = \"b\""), &["a?"]), (End("    print(a)"), &["a"])],
    );
}

#[test]
fn the_variable_of_a_loop_over_a_lent_collection_is_not_listed() {
    leaves(
        "fn f():\n    rows = [[1]]\n    for row in rows:\n        if len(row) > 0:\n            break\n        continue\n    print(rows)\n",
        &[(End("    print(rows)"), &["rows"])],
    );
}

#[test]
fn a_loop_that_took_its_collection_and_ends_early_lists_the_rest() {
    let source = "fn f():\n    rows = [[1], [2]]\n    for row in move rows:\n        print(len(row))\n        break\n";
    let found = exits(source);
    let early = found
        .iter()
        .find(|exit| source[exit.at.start..].starts_with("break"))
        .expect("the break leaves values");
    let places: Vec<_> = early.owners.iter().map(|o| o.1.as_str()).collect();
    assert_eq!(places.first(), Some(&"row"), "{places:?}");
    assert_eq!(places.len(), 2, "{places:?}");
    // The element that the loop gave out ends with each pass.
    let source = "fn f():\n    for row in [[1], [2]]:\n        print(len(row))\n";
    let found = exits(source);
    assert!(
        found
            .iter()
            .any(|exit| exit.owners.iter().any(|o| o.1 == "row" && o.2 == "live")),
        "no end of row in {source}"
    );
}
