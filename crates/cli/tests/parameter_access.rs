//! M4.4.2: a function says what it does with its parameters.
//! @spec FR-12, NFR-2
mod ownership;
mod semantics;
mod support;

use ownership::{help, one, passes, rejects, related, report, says};
use report::Source;
use serde_json::json;

const DECLARED: &str =
    "record P:\n    name: str\n    n: int\nrecord V:\n    x: float\n    y: float\n";

/// The access of the parameter that is marked with «» in a program without a message.
fn access(marked: &str) -> Option<&'static str> {
    let program = ownership::marked(marked);
    let file = Source::new("main.dusa", program.source.as_str());
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "{}", program.source);
    let checked = check::check(&file, &parsed);
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.is_empty(), "{codes:?} in {}", program.source);
    checked.parameter_access(program.primary[0].start as u32)
}

#[test]
fn a_function_that_takes_the_whole_owns_the_parameter() {
    for body in [
        "return a",
        "b = a\n    return b",
        "b = [a]\n    return b[0].copy()",
        "all.append(a)\n    return []",
        "d[\"k\"] = a\n    return []",
        "drop(a)\n    return []",
        "b = move a\n    return b",
        "return eat(move a)",
        "if c:\n        return a\n    return []",
        "x = a if c else []\n    return x",
        "t = (a, 1)\n    return []",
        "for v in move a:\n        print(v)\n    return []",
    ] {
        let source = format!(
            "fn eat(owned x: list[int]) -> list[int]:\n    return x\nfn f(«a»: list[int], c: bool, write all: list[list[int]], write d: dict[str, list[int]]) -> list[int]:\n    {body}\n"
        );
        assert_eq!(access(&source), Some("owned"), "{body}");
    }
}

#[test]
fn reading_leaves_an_owner_read_and_a_value_copied() {
    for body in [
        "pass",
        "print(a)",
        "n = len(a)",
        "x = a[0]",
        "b = a.copy()",
        "look(a)",
        "for v in a:\n        print(v)",
        "b = [v for v in a]",
        "b = 1 in a",
        "b = $\"{a}\"",
    ] {
        let source =
            format!("fn look(x: list[int]):\n    pass\nfn f(«a»: list[int]):\n    {body}\n");
        assert_eq!(access(&source), Some("read"), "{body}");
    }
    for (ty, body) in [
        ("int", "pass"),
        ("int", "m = a"),
        ("bool", "print(a)"),
        ("float", "b = [a]"),
        ("V", "b = a"),
        ("tuple[int, bool]", "b = a"),
    ] {
        let source = format!("{DECLARED}fn f(«a»: {ty}):\n    {body}\n");
        assert_eq!(access(&source), Some("copy"), "{ty}: {body}");
    }
    assert_eq!(
        access(&format!("{DECLARED}fn f(«a»: V) -> V:\n    return a\n")),
        Some("copy")
    );
    assert_eq!(access("fn f(«a»: str):\n    print(a)\n"), Some("read"));
}

#[test]
fn a_written_word_is_the_access() {
    for (word, body) in [
        ("read", "print(a)"),
        ("write", "a.append(1)"),
        ("copy", "a += 1"),
        ("owned", "print(a)"),
    ] {
        let ty = if word == "copy" { "int" } else { "list[int]" };
        let source = format!("fn f({word} «a»: {ty}):\n    {body}\n");
        assert_eq!(access(&source), Some(word), "{word}");
    }
}

#[test]
fn a_public_function_never_owns_without_the_word() {
    for (params, body, word) in [
        ("«a»: list[int]", "print(a)", "read"),
        ("«a»: str", "pass", "read"),
        ("«a»: int", "print(a)", "copy"),
        ("owned «a»: list[int]", "drop(a)", "owned"),
    ] {
        let source = format!("public fn f({params}):\n    {body}\n");
        assert_eq!(access(&source), Some(word), "{source}");
    }
    for take in [
        "return «data»",
        "b = «data»\n    return []",
        "drop(«data»)\n    return []",
        "eat(move «data»)\n    return []",
    ] {
        let value = rejects(
            &format!(
                "fn eat(owned x: list[int]):\n    pass\npublic fn f(‹parameter|data›: list[int]) -> list[int]:\n    {take}\n"
            ),
            "M3107",
            &["parameter"],
        );
        says(
            &value,
            "Cannot move parameter data",
            "A public function must declare that it takes ownership of data.",
            &["Use owned data to take ownership from the caller."],
        );
    }
}

#[test]
fn a_parameter_that_reads_is_not_taken() {
    let value = rejects(
        "fn f(read ‹parameter|data›: list[int]) -> list[int]:\n    return «data»\n",
        "M3107",
        &["parameter"],
    );
    says(
        &value,
        "Cannot move parameter data",
        "The parameter read data only lends the value.",
        &["Use owned data to take ownership from the caller."],
    );
}

#[test]
fn a_part_never_makes_a_parameter_owned() {
    let value = rejects(
        &format!("{DECLARED}fn f(‹parameter|p›: P):\n    name = «p.name»\n"),
        "M3107",
        &["parameter"],
    );
    assert_eq!(value["message"], "Cannot move p.name out of parameter p");
    assert_eq!(
        help(&value),
        [
            "Use p.name.copy() for an independent copy.",
            "Use owned p to take the whole record from the caller."
        ]
    );
    // Reading a name out of a record leaves the record with its caller.
    let source = format!(
        "{DECLARED}fn greet(«p»: P):\n    print(p.name)\n    name = p.name.copy()\n    n = p.n\nfn f():\n    ann = P(\"Ann\", 1)\n    greet(ann)\n    greet(ann)\n"
    );
    assert_eq!(access(&source), Some("read"));
    passes(&format!(
        "{DECLARED}fn f(owned p: P):\n    name = p.name\n    print(name)\n"
    ));
}

#[test]
fn functions_that_call_each_other_need_no_word() {
    let source = "fn one(«x»: list[int], n: int):\n    if n > 0:\n        two(x, n - 1)\nfn two(x: list[int], n: int):\n    one(x, n)\n";
    assert_eq!(access(source), Some("read"));
    let source = "fn one(x: list[int], n: int) -> list[int]:\n    if n > 0:\n        return two(move x, n - 1)\n    return x\nfn two(«x»: list[int], n: int) -> list[int]:\n    return one(move x, n)\n";
    assert_eq!(access(source), Some("owned"));
    let source = "fn r(«x»: list[int], n: int):\n    if n > 0:\n        r(x, n - 1)\n";
    assert_eq!(access(source), Some("read"));
}

#[test]
fn the_message_of_a_missing_value_is_the_planned_one() {
    let source = "fn clear(write items: list[int]):\n    saved = items\n    return\n";
    let (plain, values) = report(source, 1);
    assert_eq!(
        plain,
        "error[M3110]: Cannot leave write parameter items without a value\n  --> main.dusa:2:13\n   |\n 2 |     saved = items\n   |             ^^^^^\n  parameter  main.dusa:1:16  fn clear(write items: list[int]):\n  exit       main.dusa:3:5   return\n  cause: The caller needs a value for items when clear returns.\n  help: Give items a new value before this return.\n"
    );
    let place = |line, column, offset, end_column, end_offset| json!({"file":"main.dusa","start":{"line":line,"column":column,"offset":offset},"end":{"line":line,"column":end_column,"offset":end_offset}});
    assert_eq!(
        values[0],
        json!({"schema":1,"kind":"diagnostic","code":"M3110","severity":"error",
            "message":"Cannot leave write parameter items without a value",
            "cause":"The caller needs a value for items when clear returns.",
            "span":place(2, 13, 46, 18, 51),
            "related":[{"label":"parameter","span":place(1, 16, 15, 21, 20)},
                       {"label":"exit","span":place(3, 5, 56, 11, 62)}],
            "help":[{"message":"Give items a new value before this return.","edits":[]}]})
    );
}

#[test]
fn a_write_parameter_may_be_taken_when_it_is_given_back_on_every_path() {
    for body in [
        "saved = items\n    items = []",
        "saved = items\n    if c:\n        items = [1]\n    else:\n        items = [2]",
        "if c:\n        saved = items\n        items = []\n        return",
        "saved = items\n    for i in 0 to 3:\n        print(i)\n    items = saved",
        "saved = items\n    items = []\n    return",
        "saved = items\n    panic(\"no\")",
    ] {
        passes(&format!(
            "fn f(write items: list[int], c: bool):\n    {body}\n"
        ));
    }
    let value = rejects(
        "fn f(write ‹parameter|items›: list[int], c: bool):\n    saved = «items»\n    if c:\n        ‹exit|return›\n    items = []\n",
        "M3110",
        &["parameter", "exit"],
    );
    assert_eq!(
        value["cause"],
        "The caller needs a value for items when f returns."
    );
    // One message for one take, also with several exits.
    let (_, values) = report(
        "fn f(write items: list[int], c: bool):\n    saved = items\n    if c:\n        return\n    return\n",
        1,
    );
    assert_eq!(values[0]["code"], "M3110");
}

#[test]
fn a_function_that_can_end_without_the_value_names_its_end() {
    for source in [
        "fn f(write items: list[int]):\n    saved = «items»\n",
        "fn f(write items: list[int], c: bool):\n    saved = «items»\n    if c:\n        items = []\n",
    ] {
        let value = one(source, "M3110");
        says(
            &value,
            "Cannot leave write parameter items without a value",
            "The function can end without restoring items.",
            &["Give items a new value before the function ends."],
        );
        let places = related(&value);
        let labels: Vec<_> = places.iter().map(|(label, _)| label.as_str()).collect();
        assert_eq!(labels, ["parameter", "exit"]);
        let plain = ownership::marked(source).source;
        assert!(
            places[1].1.start >= plain.rfind("\n    ").unwrap(),
            "{places:?} in {plain}"
        );
    }
}

#[test]
fn a_return_that_takes_the_value_offers_a_copy() {
    let value = one(
        "fn f(write items: list[int]) -> list[int]:\n    return «items»\n",
        "M3110",
    );
    assert!(
        help(&value)
            .contains(&"Return items.copy() to leave the caller's value intact.".to_owned()),
        "{value}"
    );
    passes("fn f(write items: list[int]) -> list[int]:\n    return items.copy()\n");
}

#[test]
fn a_missing_part_is_named() {
    let value = rejects(
        &format!("{DECLARED}fn f(write ‹parameter|p›: P):\n    w = «p.name»\n    ‹exit|return›\n"),
        "M3110",
        &["parameter", "exit"],
    );
    assert_eq!(
        value["message"],
        "Cannot leave write parameter p without p.name"
    );
    assert_eq!(
        help(&value),
        ["Give p.name a new value before this return."]
    );
    passes(&format!(
        "{DECLARED}fn f(write p: P):\n    w = p.name\n    p.name = \"b\"\n"
    ));
}
