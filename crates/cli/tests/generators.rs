//! Generators, dictionaries and prefix forms have a type or a state of their own.
//! @spec FR-3, FR-4, NFR-2
mod findings;
mod occurrences;
mod places;
mod semantics;
mod support;
use findings::{Told, at};
use occurrences::types;
use places::later;
use semantics::accepts;

/// A function with a list of integers, a list of texts and these lines.
fn body(lines: &str) -> String {
    let mut source = String::from("fn f(xs: list[int], names: list[str]):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// One error of `code` at the «marked» place, whose words name every part.
fn told(lines: &str, code: &str, parts: &[&str]) -> Told {
    let mut found = at(&body(lines), &[code]);
    let found = found.pop().unwrap();
    for part in parts {
        assert!(
            found.words().contains(part),
            "no {part} in {}",
            found.words()
        );
    }
    found
}

#[test]
fn a_generator_has_a_type_of_its_own() {
    types(
        &body("«g» = (x for x in xs)\n_ = «g»"),
        &["generator[i64]", "generator[i64]"],
    );
    types(
        &body("«g» = ((x, n) for x in xs for n in names)"),
        &["generator[tuple[i64, str]]"],
    );
    types(
        &body("«g» = (n for x in xs if x > 0 for n in names)"),
        &["generator[str]"],
    );
    at("fn f(g: «generator»[int]):\n    pass\n", &["M2002"]);
}

#[test]
fn a_generator_is_not_its_item() {
    let found = told(
        "g = (x for x in xs)\n«n»: int = g",
        "M2030",
        &["generator[i64]"],
    );
    assert!(!found.related.is_empty(), "{}", found.words());
    told("«n»: int = (x for x in xs)", "M2030", &["generator[i64]"]);
    told(
        "g = (x for x in xs)\n_ = g «+» 1",
        "M2014",
        &["generator[i64]"],
    );
}

#[test]
fn a_generator_is_neither_counted_nor_indexed() {
    told(
        "g = (x for x in xs)\n_ = len(«g»)",
        "M2025",
        &["generator[i64]"],
    );
    told(
        "g = (x for x in xs)\n_ = «g»[0]",
        "M2018",
        &["generator[i64]"],
    );
}

#[test]
fn a_loop_over_a_generator_binds_its_item() {
    types(
        &body("g = (x for x in xs)\nfor «a» in g:\n    pass"),
        &["i64"],
    );
    accepts(&body("for a in (x for x in xs):\n    n: int = a"));
    told(
        "g = (x for x in xs)\nfor a in g:\n    «s»: str = a",
        "M2030",
        &["i64"],
    );
}

#[test]
fn reductions_take_a_generator() {
    for name in ["sum", "min", "max"] {
        accepts(&body(&format!("n: int = {name}(x for x in xs)")));
        accepts(&body(&format!("g = (x for x in xs)\nn: int = {name}(g)")));
        accepts(&body(&format!(
            "n: int = {name}(x * 2 for x in xs if x > 0)"
        )));
        told(
            &format!("«s»: str = {name}(x for x in xs)"),
            "M2030",
            &["i64"],
        );
        told(
            &format!("g = (x for x in xs)\n«s»: str = {name}(g)"),
            "M2030",
            &["i64"],
        );
    }
}

#[test]
fn an_open_item_settles_the_generator() {
    let open = "x = []\ng = (y for y in x)\nx.append(\"a\")";
    types(
        &body("x = []\n«g» = (y for y in x)\nx.append(\"a\")\n_ = «g»"),
        &["generator[str]", "generator[str]"],
    );
    told(
        &format!("{open}\n«n»: int = g"),
        "M2030",
        &["generator[str]"],
    );
    told(
        &format!("{open}\nfor a in g:\n    «n»: int = a"),
        "M2030",
        &["str"],
    );
}

#[test]
fn a_comprehension_of_a_dictionary_knows_its_variable() {
    types(
        &body("«d» = {x: 1 for x in xs}\n«e» = {n: x for x in xs for n in names}"),
        &["dict[i64, i64]", "dict[str, i64]"],
    );
    accepts(&body(
        "d: dict[int, str] = {x: n for x in xs for n in names}",
    ));
    told("_ = {x: 1 for x in xs}\n_ = «x»", "M2002", &["x"]);
    types(
        &body("«a» = [x for x in xs]\n«b» = {x for x in xs}"),
        &["list[i64]", "set[i64]"],
    );
}

#[test]
fn a_written_dictionary_has_the_types_of_its_items() {
    types(
        &body("«d» = {\"a\": 1, \"b\": 2}\n«e» = {1: names}"),
        &["dict[str, i64]", "dict[i64, list[str]]"],
    );
    accepts(&body("d: dict[str, u8] = {\"a\": 1}\nn: u8 = d[\"a\"]"));
    told("d = {\"a\": 1}\n«s»: str = d", "M2030", &["dict[str, i64]"]);
    for lines in [
        "_ = {\"a\": 1, «2»: 3}",
        "_ = {\"a\": 1, \"b\": «\"c\"»}",
        "_: dict[str, int] = {\"a\": «\"b\"»}",
        "_: dict[str, int] = {«1»: 2}",
    ] {
        let found = at(&body(lines), &["M2008"]);
        assert!(!found[0].related.is_empty(), "{lines}");
    }
}

#[test]
fn an_empty_dictionary_waits_for_its_module() {
    later(&body("_ = «{}»"), "M11");
}

#[test]
fn prefix_forms_wait_for_their_modules() {
    for (form, module) in [("shared x", "M11"), ("borrow x", "M4")] {
        later(&format!("fn f(x: int):\n    _ = «{form}»\n"), module);
        later(
            &format!("fn f(x: int):\n    y = «{form}»\n    s: str = y\n"),
            module,
        );
    }
    later(
        "fn f(x: shared[int]):\n    y = «weak x»\n    s: str = y\n",
        "M11",
    );
    later(
        "async fn g() -> int = 1\nasync fn f():\n    t = «spawn g()»\n    a = «await t»\n    s: str = a\n",
        "M18",
    );
}

#[test]
fn a_moved_value_keeps_its_type() {
    accepts("fn f(x: int):\n    y: int = move x\n");
    at("fn f(x: int):\n    «y»: str = move x\n", &["M2030"]);
    later("fn f(x: int):\n    _ = «shared x»\n", "M11");
}
