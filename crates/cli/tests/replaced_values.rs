//! M4.10.1: a replaced value is listed wherever it lies.
//! @spec FR-11

use report::Source;

/// The owners of each exit that has some, in source order: a place, `?` behind it for a maybe.
fn exits(source: &str) -> Vec<Vec<String>> {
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
        .collect();
    found.sort_by_key(|exit| (exit.range.start, exit.range.end));
    found
        .into_iter()
        .map(|exit| {
            exit.owners
                .into_iter()
                .map(|(_, place, state)| {
                    assert!(["live", "maybe"].contains(&state), "{state}");
                    format!("{place}{}", if state == "maybe" { "?" } else { "" })
                })
                .collect()
        })
        .collect()
}

/// The exits, each owner written as `one|other` where an element may have either name.
fn leaves(source: &str, expected: &[&[&str]]) {
    let found = exits(source);
    let fits = found.len() == expected.len()
        && found.iter().zip(expected).all(|(owners, words)| {
            owners.len() == words.len()
                && owners
                    .iter()
                    .zip(words.iter())
                    .all(|(owner, word)| word.split('|').any(|one| one == owner))
        });
    assert!(
        fits,
        "expected {expected:?}\nfound    {found:?}\nin\n{source}"
    );
}

#[test]
fn an_entry_of_a_dictionary_is_replaced_only_when_it_is_there() {
    for (source, expected) in [
        (
            "fn f():\n    d: dict[str, str] = {}\n    d[\"a\"] = \"b\"\n",
            &[&["d[_]?"][..], &["d"]] as &[&[&str]],
        ),
        (
            "fn f():\n    d = {\"a\": \"x\"}\n    d[\"a\"] = \"b\"\n",
            &[&["d[_]?"], &["d"]],
        ),
        (
            "fn f(write d: dict[str, str]):\n    d[\"a\"] = \"b\"\n",
            &[&["d[_]?"]],
        ),
        (
            "fn f(write d: dict[str, list[int]]):\n    k = \"k\"\n    d[k] = [1]\n",
            &[&["d[_]?"]],
        ),
        (
            "fn f():\n    d: dict[str, str] = {}\n    for i in 0 to 2:\n        d[\"a\"] = \"b\"\n",
            &[&["d[_]?"], &["d"]],
        ),
    ] {
        leaves(source, expected);
    }
    // A value that is copied ends nothing.
    leaves(
        "fn f():\n    d: dict[str, int] = {}\n    d[\"a\"] = 1\n",
        &[&["d"]],
    );
}

#[test]
fn an_element_of_a_list_is_there() {
    leaves(
        "fn f():\n    xs = [\"a\"]\n    xs[0] = \"b\"\n",
        &[&["xs[_]|xs[0]"], &["xs"]],
    );
    leaves(
        "fn f(write xs: list[str], i: int):\n    xs[i] = \"b\"\n",
        &[&["xs[_]|xs[i]"]],
    );
}

#[test]
fn a_store_through_something_lent_lists_the_old_value() {
    leaves(
        "fn f():\n    rows = [[\"a\"]]\n    for row in rows:\n        row[0] = \"x\"\n",
        &[&["row[_]|row[0]"], &["rows"]],
    );
    leaves(
        "fn f(write rows: list[list[str]]):\n    for row in rows:\n        row[0] = \"x\"\n",
        &[&["row[_]|row[0]"]],
    );
    leaves(
        "record P:\n    name: str\nfn f():\n    all = [P(\"a\")]\n    for p in all:\n        p.name = \"x\"\n",
        &[&["p.name"], &["all"]],
    );
    leaves(
        "record P:\n    name: str\nfn f(write all: list[P]):\n    for p in all:\n        p.name = \"x\"\n",
        &[&["p.name"]],
    );
    // At two levels of loops.
    leaves(
        "fn f():\n    g = [[[\"a\"]]]\n    for mid in g:\n        for row in mid:\n            row[0] = \"x\"\n",
        &[&["row[_]|row[0]"], &["g"]],
    );
    leaves(
        "record P:\n    name: str\nfn f():\n    g = [[P(\"a\")]]\n    for row in g:\n        for p in row:\n            p.name = \"x\"\n",
        &[&["p.name"], &["g"]],
    );
    // A writable view lends as well.
    leaves(
        "fn f(s: slice[write str]):\n    s[0] = \"x\"\n",
        &[&["s[_]|s[0]"]],
    );
    leaves(
        "fn f(s: slice[write str]):\n    for i in 0 to 2:\n        s[i] = \"x\"\n",
        &[&["s[_]|s[i]"]],
    );
}

#[test]
fn a_lent_variable_is_never_listed() {
    let source = "fn f(c: bool):\n    rows = [[\"a\"]]\n    for row in rows:\n        if c:\n            break\n        if c:\n            continue\n        row[0] = \"x\"\n";
    let found = exits(source);
    assert!(
        found
            .iter()
            .flatten()
            .all(|owner| owner.trim_end_matches('?') != "row"),
        "{found:?} in\n{source}"
    );
}

#[test]
fn a_part_of_a_tuple_and_a_record_is_replaced() {
    leaves(
        "fn f():\n    t = (\"a\", \"c\")\n    t[0] = \"b\"\n",
        &[&["t[0]"], &["t"]],
    );
    leaves(
        "record P:\n    name: str\nfn f():\n    p = P(\"a\")\n    p.name = \"b\"\n",
        &[&["p.name"], &["p"]],
    );
    // A part that was moved out has nothing to end.
    leaves(
        "fn f():\n    t = (\"a\", \"c\")\n    u = t[0]\n    t[0] = \"b\"\n",
        &[&["u", "t"]],
    );
}

#[test]
fn a_return_in_a_loop_that_took_its_collection_lists_the_rest() {
    let found = exits(
        "fn f(c: bool):\n    xs = [\"a\", \"b\"]\n    for x in move xs:\n        if c:\n            return\n        print(x)\n",
    );
    let early = &found[0];
    assert_eq!(early.len(), 2, "{found:?}");
    assert_eq!(early[0], "x", "{found:?}");
    assert!(early[1].starts_with("xs"), "{found:?}");
}

#[test]
fn a_break_of_an_inner_loop_lists_nothing_of_the_outer_one() {
    leaves(
        "fn f():\n    for i in 0 to 2:\n        a = \"a\"\n        for j in 0 to 2:\n            b = \"b\"\n            break\n        print(a)\n",
        &[&["b"], &["a"]],
    );
    let source = "fn f():\n    xs = [[\"a\"]]\n    ys = [\"b\"]\n    for x in move xs:\n        for y in move ys.copy():\n            print(y)\n            break\n        print(len(x))\n";
    let found = exits(source);
    // Only the inner variable and what is left of its copy end with the inner `break`.
    let inner = found
        .iter()
        .find(|owners| owners.first().is_some_and(|owner| owner == "y"))
        .expect("the break");
    assert!(
        inner
            .iter()
            .all(|owner| !["x", "a", "xs", "ys"].contains(&owner.as_str())),
        "{found:?}"
    );
}

#[test]
fn a_second_value_keeps_the_place_of_the_first_in_the_order() {
    leaves(
        "fn f():\n    a = \"a\"\n    b = \"b\"\n    a = \"c\"\n",
        &[&["a"], &["b", "a"]],
    );
    leaves(
        "fn f(c: bool):\n    a = \"a\"\n    b = \"b\"\n    if c:\n        a = \"c\"\n",
        &[&["a"], &["b", "a"]],
    );
    leaves(
        "fn f():\n    a = \"a\"\n    b = \"b\"\n    for i in 0 to 2:\n        a = \"c\"\n",
        &[&["a"], &["b", "a"]],
    );
    // Two paths with another order: the first assignment of each in the source decides.
    leaves(
        "fn f(c: bool):\n    a: str\n    b: str\n    if c:\n        a = \"a\"\n        b = \"b\"\n    else:\n        b = \"b\"\n        a = \"a\"\n",
        &[&["b", "a"]],
    );
    leaves(
        "fn f(c: bool):\n    a: str\n    b: str\n    if c:\n        b = \"b\"\n        a = \"a\"\n    else:\n        a = \"a\"\n        b = \"b\"\n",
        &[&["a", "b"]],
    );
}

#[test]
fn the_exits_in_the_body_of_a_closure_are_listed() {
    leaves(
        "fn f():\n    g = fn () -> int:\n        x = \"x\"\n        return len(x)\n    print(g())\n",
        &[&["x"], &["g"]],
    );
    leaves(
        "fn f():\n    g = fn (c: bool) -> unit:\n        x = \"x\"\n        if c:\n            return\n        x = \"y\"\n    g(True)\n",
        &[&["x"], &["x"], &["x"], &["g"]],
    );
}
