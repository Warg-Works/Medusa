//! M4.3.1: a value that was moved cannot be used again.
//! @spec FR-11 (OWN18), NFR-2
mod ownership;
mod semantics;
mod support;

use ownership::{help, marked, messages, one, passes, rejects, related, report, words};
use report::Source;

fn function(params: &str, lines: &str) -> String {
    let mut source = format!("fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// A use of `name` after the move at ‹moved|…› is M3101 at the «use».
fn gone(input: &str, name: &str) -> serde_json::Value {
    let value = rejects(input, "M3101", &["moved"]);
    assert_eq!(
        value["message"],
        format!("Cannot use {name} after it was moved"),
        "{input}"
    );
    value
}

#[test]
fn the_message_of_an_earlier_pass_is_the_planned_one() {
    let source = "fn main():\n    name = \"Ada\"\n    for i in 0 to 2:\n        saved = name\n";
    let (plain, values) = report(source, 1);
    assert_eq!(
        plain,
        "error[M3101]: Cannot use name after it was moved\n  --> main.dusa:4:17\n   |\n 4 |         saved = name\n   |                 ^^^^\n  moved  main.dusa:4:17  saved = name\n  cause: An earlier pass through the loop moved name into saved.\n  help: Use saved = name.copy() to keep name and save an independent copy.\n"
    );
    let span = serde_json::json!({"file":"main.dusa","start":{"line":4,"column":17,"offset":65},"end":{"line":4,"column":21,"offset":69}});
    assert_eq!(
        values[0],
        serde_json::json!({"schema":1,"kind":"diagnostic","code":"M3101","severity":"error",
            "message":"Cannot use name after it was moved",
            "cause":"An earlier pass through the loop moved name into saved.",
            "span":span,
            "related":[{"label":"moved","span":span}],
            "help":[{"message":"Use saved = name.copy() to keep name and save an independent copy.","edits":[]}]})
    );
}

#[test]
fn each_form_that_takes_a_value_ends_it() {
    for take in [
        "b = ‹moved|a›",
        "b: list[int] = ‹moved|a›",
        "b = [‹moved|a›]",
        "b = (‹moved|a›, 1)",
        "b = {\"k\": ‹moved|a›}",
        "_ = ‹moved|a›",
        "b = move ‹moved|a›",
        "b = (‹moved|a›)",
        "drop(‹moved|a›)",
        "keep(move ‹moved|a›)",
        "both.append(‹moved|a›)",
        "both.insert(0, ‹moved|a›)",
        "_ = both.replace(0, ‹moved|a›)",
        "d[\"k\"] = ‹moved|a›",
        "b = loop:\n    break ‹moved|a›",
        "for v in move ‹moved|a›:\n    print(v)",
        "n, b = 1, ‹moved|a›",
    ] {
        let input = format!(
            "fn keep(owned x: list[int]):\n    pass\n{}",
            function(
                "write both: list[list[int]], write d: dict[str, list[int]]",
                &format!("a = [1]\n{take}\nprint(«a»)")
            )
        );
        gone(&input, "a");
    }
}

#[test]
fn each_form_of_use_of_a_moved_value_is_refused() {
    for using in [
        "print(«a»)",
        "c = «a»",
        "_ = «a»[0]",
        "«a»[0] = 2",
        "«a»[0] += 2",
        "«a».append(2)",
        "«a».reverse()",
        "_ = «a».copy()",
        "_ = len(«a»)",
        "_ = 1 in «a»",
        "_ = «a» == [1]",
        "_ = $\"{«a»}\"",
        "look(«a»)",
        "change(«a»)",
        "keep(move «a»)",
        "c = [«a»]",
        "for v in «a»:\n    print(v)",
        "_ = [v for v in «a»]",
        "drop(«a»)",
    ] {
        let input = format!(
            "fn keep(owned x: list[int]):\n    pass\nfn look(x: list[int]):\n    pass\nfn change(write x: list[int]):\n    pass\n{}",
            function("", &format!("a = [1]\nb = ‹moved|a›\n{using}"))
        );
        gone(&input, "a");
    }
    gone(
        &function("", "a = [1]\nb = ‹moved|a›\nreturn «a»")
            .replace("fn f():", "fn f() -> list[int]:"),
        "a",
    );
}

#[test]
fn an_owner_of_each_kind_moves() {
    for value in ["\"x\"", "[1]", "{\"a\": 1}", "{1, 2}"] {
        let input = function("", &format!("a = {value}\nb = ‹moved|a›\nc = «a»"));
        gone(&input, "a");
    }
    gone(
        &format!(
            "record R:\n    n: str\n{}",
            function("", "a = R(\"x\")\nb = ‹moved|a›\nc = «a»")
        ),
        "a",
    );
    gone(
        &function("owned a: list[int]", "b = ‹moved|a›\nc = «a»"),
        "a",
    );
}

#[test]
fn a_copyable_value_stays_and_move_ends_it_all_the_same() {
    passes(&function("", "n = 1\nm = n\nxs = [n]\n_ = (n, m, xs)"));
    passes(&function("", "t = (1, True)\nu = t\n_ = (t, u)"));
    let value = gone(&function("", "n = 1\nm = move ‹moved|n›\nprint(«n»)"), "n");
    assert_eq!(help(&value), ["Omit move to copy n."]);
}

#[test]
fn a_move_on_one_path_is_refused_behind_the_join() {
    let value = rejects(
        &function(
            "c: bool",
            "x = [1]\nif ‹when true|c›:\n    y = ‹moved|x›\nprint(«x»)",
        ),
        "M3101",
        &["moved", "when true"],
    );
    assert_eq!(
        value["message"],
        "Cannot use x because it may have been moved"
    );
    assert_eq!(value["cause"], "This branch moves x.");
    let value = rejects(
        &function(
            "c: bool",
            "x = [1]\nif ‹when false|c›:\n    pass\nelse:\n    y = ‹moved|x›\nprint(«x»)",
        ),
        "M3101",
        &["moved", "when false"],
    );
    assert_eq!(
        value["message"],
        "Cannot use x because it may have been moved"
    );
    assert_eq!(value["cause"], "This branch moves x.");
    // The other arm leaves the function, so no path reaches the use with a moved value.
    passes(&function(
        "c: bool",
        "x = [1]\nif c:\n    y = x\n    return\nprint(x)",
    ));
    // Moved in both arms, or given back in both.
    messages(
        &function(
            "c: bool",
            "x = [1]\nif c:\n    y = x\nelse:\n    z = x\nprint(x)",
        ),
        &[("M3101", 7, "x")],
    );
    passes(&function(
        "c: bool",
        "x = [1]\nif c:\n    y = x\n    x = [2]\nelse:\n    z = x\n    x = [3]\nprint(x)",
    ));
    messages(
        &function("c: bool", "x = [1]\ny = x\nif c:\n    x = [2]\nprint(x)"),
        &[("M3101", 6, "x")],
    );
}

#[test]
fn a_move_in_a_loop_counts_for_the_next_pass() {
    // The move may be the use itself, and `continue` goes back as the end of the body does.
    for lines in [
        "x = \"a\"\nfor i in 0 to 3:\n    print(«x»)\n    y = ‹moved|x›\n    continue",
        "x = \"a\"\nwhile c:\n    y = «x»",
        "x = \"a\"\nwhile c:\n    if c:\n        y = «x»\n        continue",
    ] {
        let program = marked(&function("c: bool", lines));
        let place = program.primary[0].clone();
        let moved = program
            .named
            .first()
            .map_or(place.clone(), |(_, range)| range.clone());
        let value = report(&program.source, 1).1.pop().unwrap();
        assert_eq!(value["code"], "M3101", "{lines}");
        assert_eq!(ownership::span(&value["span"]), place, "{lines}");
        assert!(
            value["cause"].as_str().unwrap().contains("earlier pass"),
            "{value}"
        );
        assert!(
            related(&value).contains(&("moved".to_owned(), moved)),
            "{value} for {lines}"
        );
    }
    // A new value before the next pass makes it usable.
    passes(&function(
        "",
        "x = \"a\"\nfor i in 0 to 3:\n    y = x\n    x = \"b\"\nprint(x)",
    ));
    passes(&function(
        "c: bool",
        "x = \"a\"\nwhile c:\n    y = x\n    if c:\n        x = \"b\"\n    else:\n        x = \"c\"",
    ));
    // In one arm alone it does not.
    let (found, _) = ownership::answer(&function(
        "c: bool",
        "x = \"a\"\nwhile c:\n    y = x\n    if c:\n        x = \"b\"",
    ));
    assert_eq!(found, [("M3101", 4, "x".to_owned())]);
    // Nothing runs again behind a `break`.
    passes(&function(
        "c: bool",
        "x = \"a\"\nwhile c:\n    y = x\n    break",
    ));
    passes(&function(
        "",
        "x = \"a\"\nfor i in 0 to 3:\n    x = x + \"b\"\nprint(x)",
    ));
}

#[test]
fn a_value_that_is_taken_and_given_in_one_statement_is_usable() {
    passes(&function("", "s = \"a\"\ns = s + \"x\"\nprint(s)"));
    passes(&format!(
        "fn g(owned x: list[int]) -> list[int]:\n    return x\n{}",
        function("", "xs = [1]\nxs = g(move xs)\nprint(xs)")
    ));
    passes(&function(
        "",
        "a = \"a\"\nb = \"b\"\na, b = b, a\nprint(a)\nprint(b)",
    ));
    passes(&function(
        "",
        "a = [1]\nfor i in 0 to 2:\n    b = a\n    a = b\nprint(a)",
    ));
}

#[test]
fn the_parts_of_a_statement_run_in_the_order_of_evaluation() {
    let takes = "fn g(owned x: list[int], n: int):\n    pass\nfn h(n: int, owned x: list[int]):\n    pass\n";
    gone(
        &format!(
            "{takes}{}",
            function("", "x = [1]\ng(move ‹moved|x›, len(«x»))")
        ),
        "x",
    );
    passes(&format!(
        "{takes}{}",
        function("", "x = [1]\nh(len(x), move x)")
    ));
    let value = rejects(
        &format!(
            "fn g(owned x: list[int]) -> int:\n    return 1\n{}",
            function("", "x = [1]\n«x»[0] = g(move ‹moved|x›)")
        ),
        "M3101",
        &["moved"],
    );
    assert_eq!(
        value["cause"],
        "The call to g moves x before the assignment to x[0]."
    );
    // Both arguments are taken, so the second is refused.
    gone(
        &format!(
            "fn two(owned a: list[int], owned b: list[int]):\n    pass\n{}",
            function("", "x = [1]\ntwo(move ‹moved|x›, move «x»)")
        ),
        "x",
    );
    gone(&function("", "x = [1]\npair = (‹moved|x›, «x»)"), "x");
}

#[test]
fn a_key_is_taken_by_an_assignment_and_read_by_an_update() {
    let value = gone(
        &function(
            "write groups: dict[str, list[int]]",
            "key = \"a\"\ngroups[‹moved|key›] = []\ngroups[«key»].append(1)",
        ),
        "key",
    );
    assert_eq!(
        help(&value),
        ["Use groups[key.copy()] = [] to keep key and store an independent copy."]
    );
    passes(&function(
        "write groups: dict[str, list[int]]",
        "key = \"a\"\ngroups[key.copy()] = []\ngroups[key].append(1)\nprint(key)",
    ));
    passes(&function(
        "write counts: dict[str, int]",
        "key = \"a\"\ncounts[key] += 1\ncounts[key] += 1\nprint(key)",
    ));
    gone(
        &function(
            "write names: dict[str, str]",
            "v = \"a\"\nnames[\"k\"] = ‹moved|v›\nprint(«v»)",
        ),
        "v",
    );
}

#[test]
fn a_generator_can_be_gone_over_once() {
    let made = "g = (x for x in 0 to 3)";
    for (first, second) in [
        ("for a in ‹moved|g›:\n    pass", "for b in «g»:\n    pass"),
        ("s = sum(‹moved|g›)", "m = max(«g»)"),
        ("s = min(‹moved|g›)", "for b in «g»:\n    pass"),
        ("a = [x for x in ‹moved|g›]", "b = [x for x in «g»]"),
    ] {
        let value = gone(&function("", &format!("{made}\n{first}\n{second}")), "g");
        assert_eq!(help(&value), ["Create a new generator for each pass."]);
    }
    let input = function("", &format!("{made}\nfor i in 0 to 3:\n    t = sum(«g»)"));
    let value = one(&input, "M3101");
    assert_eq!(help(&value), ["Create a new generator for each pass."]);
    passes(&function(
        "",
        "for i in 0 to 3:\n    g = (x for x in 0 to 3)\n    t = sum(g)\n    print(t)",
    ));
}

#[test]
fn a_move_by_assignment_offers_a_copy_at_the_move() {
    let value = gone(&function("", "a = [1]\nb = ‹moved|a›\nprint(«a»)"), "a");
    assert!(words(&value).contains("a.copy()"), "{value}");
    passes(&function("", "a = [1]\nb = a.copy()\nprint(a)\nprint(b)"));
}

#[test]
fn one_move_gives_one_message() {
    messages(
        &function("", "a = [1]\nb = a\nprint(a)\nprint(a)\nc = a"),
        &[("M3101", 4, "a")],
    );
    messages(
        &function("", "a = [1]\nb = [2]\nc = a\nd = b\nprint(a)\nprint(b)"),
        &[("M3101", 6, "a"), ("M3101", 7, "b")],
    );
}

#[test]
fn code_that_no_path_reaches_has_no_message() {
    for lines in [
        "a = [1]\nb = a\nreturn\nprint(a)",
        "a = [1]\nb = a\npanic(\"x\")\nprint(a)",
        "a = [1]\nfor i in 0 to 3:\n    continue\n    b = a\n    c = a",
        "a = [1]\nfor i in 0 to 3:\n    break\n    b = a\n    c = a",
        "a = [1]\nb = a\nloop:\n    pass\nprint(a)",
    ] {
        passes(&function("", lines));
    }
}

#[test]
fn the_other_functions_of_a_file_are_checked_and_the_stage_of_types_says_nothing() {
    let source = "fn g(owned y: list[int]):\n    defer print(y)\n    z = move y\n    _ = y\nfn f():\n    a = [1]\n    b = a\n    print(a)\n";
    let (found, left) = ownership::answer(source);
    assert_eq!(found, [("M3101", 8, "a".to_owned())]);
    assert_eq!(left, [2]);
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(check::types(&file, &parsed).diagnostics.is_empty());
    // A function with a type error has no message about ownership, and the others have theirs.
    let source = "fn g():\n    x: int = \"a\"\n    a = [1]\n    b = a\n    print(a)\nfn f():\n    a = [1]\n    b = a\n    print(a)\n";
    let (found, _) = ownership::answer(source);
    let found: Vec<_> = found.iter().map(|(code, line, _)| (*code, *line)).collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[1], ("M3101", 9));
}

/// The case OWN18 of the specification, as `tools/dev.py cases -- OWN18` runs it.
#[test]
fn the_case_of_the_specification_holds() {
    let read = |name: &str| {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cases/OWN18");
        std::fs::read_to_string(folder.join(name)).unwrap()
    };
    let value = report(&read("main.dusa"), 1).1.pop().unwrap();
    assert_eq!(value["code"], "M3101");
    report(&read("second.dusa"), 0);
}
