//! M27.4.2: every use that allows only one type settles the value (D-44, D-45, D-46).
//! @spec FR-3, FR-4, NFR-2
mod every;
mod findings;
mod semantics;
mod support;
use every::{Cases, answer, at_line, left_to};
use findings::at;
use report::Source;
use semantics::FILE;

const HEAD: &str = "fn gl(a: list[int]) -> int = 0
fn gsl(a: slice[int]) -> int = 0
fn gs(a: set[int]) -> int = 0
fn gk(a: dict[str, int]) -> int = 0
fn gv(a: dict[int, str]) -> int = 0
";
const PARAMS: &str = "d: list[int], s: set[int], m: dict[str, int], mv: dict[int, str], c: bool";

fn function(lines: &str, result: &str) -> String {
    let mut source = format!("{HEAD}fn f({PARAMS}){result}:\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The same lines with the type of the named value written at its first assignment.
fn written(lines: &str, name: &str, ty: &str) -> String {
    let start = format!("{name} = ");
    assert!(lines.contains(&start), "no assignment of {name}");
    lines.replacen(&start, &format!("{name}: {ty} = "), 1)
}

/// A message without the name of the list: code, line, characters to the end of the
/// line, which a written type in front does not change, and words.
type Said = (&'static str, usize, usize, String);

fn said(source: &str) -> Vec<Said> {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    let mut said: Vec<_> = found
        .messages
        .into_iter()
        .map(|(code, range, mut words)| {
            for name in ["x", "y", "v", "w"] {
                words = words.replace(&format!(" of {name} has"), " has");
            }
            let line = at_line(source, range.start).0;
            let rest = source[range.start..].split('\n').next().unwrap();
            (code, line, rest.chars().count(), words)
        })
        .collect();
    said.sort();
    said
}

/// Line, kind and type of each operation.
fn recorded(text: &str) -> Vec<(usize, &'static str, Option<String>)> {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    let mut found: Vec<_> = check::check(&source, &parsed)
        .operations()
        .into_iter()
        .map(|o| (at_line(text, o.range.start as usize).0, o.kind, o.ty))
        .collect();
    found.sort();
    found
}

/// The program passes as its written form does, with the same operations.
fn passes(lines: &str, name: &str, ty: &str, result: &str) {
    let open = function(lines, result);
    let full = function(&written(lines, name, ty), result);
    assert_eq!(said(&full), [], "the written form:\n{full}");
    assert_eq!(said(&open), [], "{open}");
    assert_eq!(recorded(&open), recorded(&full), "written form:\n{full}");
}

/// A value whose list, set or dictionary has no type where it is made.
#[derive(Clone, Copy)]
struct Value {
    /// The lines that make `v`.
    made: &'static str,
    /// The name and type that the written form writes down.
    name: &'static str,
    written: &'static str,
    /// The type of `v`.
    ty: &'static str,
    /// The type of what a `for` loop reads, when reading it gives the whole type.
    item: Option<&'static str>,
    /// A value of the type of `v`.
    typed: &'static str,
    /// A function that takes `v`.
    taker: &'static str,
    /// A write at an index.
    write: Option<&'static str>,
}

const LIST: Value = Value {
    made: "v = []",
    name: "v",
    written: "list[int]",
    ty: "list[int]",
    item: Some("int"),
    typed: "d",
    taker: "gl",
    write: Some("v[0] = 1"),
};
const SLICE: Value = Value {
    made: "x = []\nv = x[0 to 1]",
    name: "x",
    written: "list[int]",
    ty: "slice[int]",
    typed: "d[0 to 1]",
    taker: "gsl",
    ..LIST
};
const SLICE_OF_SLICE: Value = Value {
    made: "x = []\nv = x[0 to 2][0 to 1]",
    ..SLICE
};
const COPY_OF_SLICE: Value = Value {
    made: "x = []\nv = x[0 to 1].copy()",
    name: "x",
    ..LIST
};
const COMPREHENSION_OF_SLICE: Value = Value {
    made: "x = []\nv = [a for a in x[0 to 1]]",
    name: "x",
    ..LIST
};
const NEVER_LIST: Value = Value {
    made: "v = [panic(\"a\") for i in d]",
    ..LIST
};
const NEVER_SET: Value = Value {
    made: "v = {panic(\"a\") for i in d}",
    written: "set[int]",
    ty: "set[int]",
    typed: "s",
    taker: "gs",
    write: None,
    ..LIST
};
const NEVER_KEY: Value = Value {
    made: "v = {panic(\"a\"): 1 for i in d}",
    written: "dict[str, int]",
    ty: "dict[str, int]",
    item: Some("str"),
    typed: "m",
    taker: "gk",
    write: Some("v[\"a\"] = 1"),
    ..LIST
};
const NEVER_VALUE: Value = Value {
    made: "v = {1: panic(\"a\") for i in d}",
    written: "dict[int, str]",
    ty: "dict[int, str]",
    item: None,
    typed: "mv",
    taker: "gv",
    write: Some("v[1] = \"a\""),
    ..LIST
};
const NEVER_BOTH: Value = Value {
    made: "v = {panic(\"a\"): panic(\"a\") for i in d}",
    item: None,
    ..NEVER_KEY
};

/// Each use that allows only one type, beside the written form.
fn every_use(value: Value) {
    let Value {
        made,
        name,
        written,
        ty,
        item,
        typed,
        taker,
        write,
    } = value;
    let mut uses = vec![
        (format!("k: {ty} = v"), String::new()),
        (format!("_ = {taker}(v)"), String::new()),
        ("return v".to_owned(), format!(" -> {ty}")),
        (format!("k: {ty}? = v"), String::new()),
        (format!("v = {typed}"), String::new()),
        (format!("if c:\n    v = {typed}"), String::new()),
        (format!("for q in d:\n    v = {typed}"), String::new()),
        (format!("w = [v]\nk: list[{ty}] = w"), String::new()),
    ];
    if let Some(item) = item {
        uses.push((format!("for a in v:\n    k: {item} = a"), String::new()));
    }
    if let Some(write) = write {
        uses.push((write.to_owned(), String::new()));
    }
    let mut cases = Cases::default();
    for (line, result) in uses {
        let lines = format!("{made}\n{line}");
        cases.case(lines.replace('\n', "; "), || {
            passes(&lines, name, written, &result);
        });
    }
    cases.finish();
}

#[test]
fn an_empty_list() {
    every_use(LIST);
}

#[test]
fn a_slice() {
    every_use(SLICE);
}

#[test]
fn a_slice_of_a_slice() {
    every_use(SLICE_OF_SLICE);
}

#[test]
fn a_copy_of_a_slice() {
    every_use(COPY_OF_SLICE);
}

#[test]
fn a_comprehension_of_a_slice() {
    every_use(COMPREHENSION_OF_SLICE);
}

#[test]
fn a_list_whose_item_never_completes() {
    every_use(NEVER_LIST);
}

#[test]
fn a_set_whose_item_never_completes() {
    every_use(NEVER_SET);
}

#[test]
fn a_dictionary_whose_key_never_completes() {
    every_use(NEVER_KEY);
}

#[test]
fn a_dictionary_whose_value_never_completes() {
    every_use(NEVER_VALUE);
}

#[test]
fn a_dictionary_whose_key_and_value_never_complete() {
    every_use(NEVER_BOTH);
}

/// A `for` loop reads the keys. That types the key, and says nothing about the value.
#[test]
fn a_loop_over_a_dictionary_says_nothing_about_its_value() {
    let mut cases = Cases::default();
    for (made, key) in [(NEVER_VALUE.made, "int"), (NEVER_BOTH.made, "str")] {
        let lines = format!("{made}\nfor a in v:\n    k: {key} = a");
        cases.case(lines.replace('\n', "; "), || {
            let found = answer(&function(&lines, ""));
            assert_eq!(found.codes(), ["M2007"], "{:?}", found.messages);
            assert_eq!(found.messages[0].2, "Cannot infer the value type of v");
        });
    }
    cases.finish();
}

// What a use says when it disagrees with the value.

/// The one message of the written form, and the same in the open one.
fn refused_as_written(lines: &str, name: &str, ty: &str, code: &str) {
    let full = function(&written(lines, name, ty), "");
    let expected = said(&full);
    let codes: Vec<_> = expected.iter().map(|one| one.0).collect();
    assert_eq!(codes, [code], "the written form:\n{full}");
    assert_eq!(said(&function(lines, "")), expected, "{lines}");
}

#[test]
fn a_wrong_item_behind_a_typed_slice_is_blamed_at_the_item() {
    let lines = "x = []\ny = x[0 to 1]\nk: slice[int] = y\nx.append(\"oops\")";
    refused_as_written(lines, "x", "list[int]", "M2008");
    let source = function(&lines.replace("\"oops\"", "«\"oops\"»"), "");
    let told = at(&source, &["M2008"]).pop().unwrap();
    let line = told.value["related"][0]["span"]["start"]["line"].as_u64();
    assert_eq!(line, Some(9), "{}", told.value);
}

#[test]
fn a_wrong_key_is_named_while_the_value_has_no_type() {
    let mut cases = Cases::default();
    let lines = "v = {1: panic(\"x\") for i in d}\nv[\"key\"] = 2";
    cases.case(lines, || {
        refused_as_written(lines, "v", "dict[int, int]", "M2018");
        let source = function(&lines.replace("\"key\"", "«\"key\"»"), "");
        at(&source, &["M2018"]);
    });
    // The value of that line still says what the values are.
    let lines = format!("{lines}\nk: str = v");
    cases.case(&lines, || {
        let full = function(&written(&lines, "v", "dict[int, int]"), "");
        assert_eq!(
            said(&full).iter().map(|one| one.0).collect::<Vec<_>>(),
            ["M2018", "M2030"],
            "the written form:\n{full}"
        );
        assert_eq!(said(&function(&lines, "")), said(&full));
    });
    cases.finish();
}

#[test]
fn a_copy_of_a_slice_gives_evidence_back() {
    let mut cases = Cases::default();
    for lines in [
        "x = []\ny = x[0 to 1].copy()\ny.append(1)",
        "x = []\ny = [a for a in x[0 to 1]]\ny.append(1)",
        "x = []\nfor a in x[0 to 1]:\n    k: int = a",
        "x = []\ny = x[0 to 1]\nfor a in y:\n    k: int = a",
        "x = []\ny = x[0 to 2][0 to 1]\nk: int = y[0]",
    ] {
        cases.case(lines.replace('\n', "; "), || {
            passes(lines, "x", "list[int]", "");
        });
    }
    cases.finish();
}

#[test]
fn a_typed_literal_settles_a_dictionary_when_it_is_assigned() {
    passes(
        "v = {1: panic(\"a\") for i in d}\nv = {1: 2}",
        "v",
        "dict[int, int]",
        "",
    );
}

/// A later module types these members, and no message asks for the type of the value.
#[test]
fn a_member_of_a_later_module_asks_for_no_type() {
    let mut cases = Cases::default();
    for (made, ty, line) in [
        (NEVER_SET.made, "set[int]", "v.add(1)"),
        (NEVER_VALUE.made, "dict[int, int]", "v.insert(1, 2)"),
        (NEVER_BOTH.made, "dict[int, int]", "v.insert(1, 2)"),
    ] {
        let lines = format!("{made}\n{line}");
        cases.case(lines.replace('\n', "; "), || {
            left_to(&function(&written(&lines, "v", ty), ""), "M11");
            left_to(&function(&lines, ""), "M11");
        });
    }
    // The member of a list with the same name has its type and settles the list.
    cases.case("x = []; x.insert(0, 1)", || {
        let lines = "x = []\nx.insert(0, 1)";
        passes(lines, "x", "list[int]", "");
        assert_eq!(answer(&function(lines, "")).undecided, []);
    });
    cases.finish();
}

// What gives nothing back stays so (D-45). These pass before the repairs.

#[test]
fn a_value_that_passes_no_item_on_gives_nothing_back() {
    let mut cases = Cases::default();
    for (made, line) in [
        ("y = {a for a in x}", "k: set[int] = y"),
        ("y = {a: 1 for a in x}", "k: dict[int, int] = y"),
        ("y = (a for a in x)", "for q in y:\n    k: int = q"),
        ("y = [a for a in x for b in d]", "y.append(1)"),
        ("y = [a for a in x for b in d]", "k: list[int] = y"),
    ] {
        let source = function(&format!("x = []\n{made}\n{line}"), "");
        cases.case(&source, || {
            let found = answer(&source);
            assert_eq!(found.codes(), ["M2007"], "{:?}", found.messages);
            assert_eq!(&source[found.messages[0].1.clone()], "x");
        });
    }
    cases.finish();
}

#[test]
fn a_second_clause_takes_its_type_from_the_source() {
    let source = function(
        "x = []\ny = [a for a in x for b in d]\ny.append(«\"a\"»)\nx.append(1)",
        "",
    );
    at(&source, &["M2008"]);
}
