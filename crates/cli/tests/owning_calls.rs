//! M4.4.3: a value that is handed over to an `owned` parameter says `move` (D-49).
//! @spec FR-11, FR-12, NFR-2
mod ownership;
mod semantics;
mod support;

use ownership::{help, passes, rejects, report, says, span};
use serde_json::{Value, json};

const DECLARED: &str = "record R:\n    name: str\nfn keep(owned name: str):\n    pass\n";

fn function(lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f(c: bool):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The program with the edits of each message applied.
fn edited(source: &str, values: &[Value]) -> String {
    let mut edits: Vec<_> = values
        .iter()
        .flat_map(|value| value["help"].as_array().unwrap())
        .flat_map(|help| help["edits"].as_array().unwrap())
        .map(|edit| {
            assert_eq!(edit["span"]["file"], "main.dusa");
            (span(&edit["span"]), edit["text"].as_str().unwrap())
        })
        .collect();
    edits.sort_by_key(|(range, _)| range.start);
    let mut result = source.to_owned();
    for (range, text) in edits.into_iter().rev() {
        assert!(range.is_empty(), "an edit that removes: {range:?}");
        result.insert_str(range.start, text);
    }
    result
}

#[test]
fn the_message_of_a_missing_move_is_the_planned_one() {
    let source = "fn keep(name: str) -> str:\n    return name\n\nfn main():\n    word = \"Ada\"\n    saved = keep(word)\n";
    let (plain, values) = report(source, 1);
    assert_eq!(
        plain,
        "error[M3108]: Cannot pass word to keep without move\n  --> main.dusa:6:18\n   |\n 6 |     saved = keep(word)\n   |                  ^^^^\n  parameter        main.dusa:1:9   fn keep(name: str) -> str:\n  takes ownership  main.dusa:2:12  return name\n  cause: The function takes ownership of name because it returns it.\n  help: Use keep(move word) to transfer ownership of word.\n"
    );
    let place = |line, column, offset, end_column, end_offset| json!({"file":"main.dusa","start":{"line":line,"column":column,"offset":offset},"end":{"line":line,"column":end_column,"offset":end_offset}});
    assert_eq!(
        values[0],
        json!({"schema":1,"kind":"diagnostic","code":"M3108","severity":"error",
            "message":"Cannot pass word to keep without move",
            "cause":"The function takes ownership of name because it returns it.",
            "span":place(6, 18, 89, 22, 93),
            "related":[{"label":"parameter","span":place(1, 9, 8, 13, 12)},
                       {"label":"takes ownership","span":place(2, 12, 38, 16, 42)}],
            "help":[{"message":"Use keep(move word) to transfer ownership of word.",
                     "edits":[{"span":place(6, 18, 89, 18, 89),"text":"move "}]}]})
    );
    report(&edited(source, &values), 0);
}

/// One M3108 at the «argument», whose edit is `move ` right in front of it, and the
/// program with the edit has no message.
fn missing(input: &str) -> Value {
    let program = ownership::marked(input);
    let (_, values) = report(&program.source, 1);
    assert_eq!(values[0]["code"], "M3108", "{values:?}\n{}", program.source);
    assert_eq!(span(&values[0]["span"]), program.primary[0], "{input}");
    let edits: Vec<_> = values[0]["help"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|help| help["edits"].as_array().unwrap())
        .collect();
    assert_eq!(edits.len(), 1, "{values:?}");
    assert_eq!(edits[0]["text"], "move ", "{values:?}");
    report(&edited(&program.source, &values), 0);
    values.into_iter().next().unwrap()
}

#[test]
fn an_existing_value_needs_the_word_for_an_owned_parameter() {
    let value = missing(&function("word = \"a\"\nkeep(«word»)"));
    assert_eq!(value["message"], "Cannot pass word to keep without move");
    missing(&function("word = \"a\"\nkeep(name=«word»)"));
    missing(&function(
        "xs = [\"a\"]\nif c:\n    word = \"b\"\n    keep(«word»)",
    ));
    missing(&function(
        "r = R(\"a\")\nkeep(move r.name)\nword = \"a\"\nkeep(«word»)",
    ));
    missing(&function("word = \"a\"\nkeep(\n    «word»\n)"));
    missing(&function("word = \"a\"\nkeep(name=\n    «word»,\n)"));
    missing(&function("p = (\"a\", 1)\nkeep(«p[0]»)"));
    missing(&function("r = R(\"a\")\nkeep(«r.name»)"));
}

#[test]
fn parentheses_stay_behind_the_word() {
    let input = function("word = \"a\"\nkeep((word))");
    let (_, values) = report(&input, 1);
    assert_eq!(values[0]["code"], "M3108");
    let at = input.find("(word))").unwrap();
    let place = span(&values[0]["help"][0]["edits"][0]["span"]);
    assert_eq!(place, at..at, "{values:?}");
    report(&edited(&input, &values), 0);
}

#[test]
fn a_parameter_that_is_owned_by_what_the_body_does_needs_the_word() {
    let value = rejects(
        "fn store(‹parameter|name›: str, write all: list[str]):\n    all.append(‹takes ownership|name›)\nfn f(write all: list[str]):\n    word = \"a\"\n    store(«word», all)\n",
        "M3108",
        &["parameter", "takes ownership"],
    );
    assert_eq!(
        value["cause"],
        "The function takes ownership of name because it stores it."
    );
    let value = rejects(
        "fn keep(owned ‹parameter|name›: str):\n    pass\nfn f():\n    word = \"a\"\n    keep(«word»)\n",
        "M3108",
        &["parameter"],
    );
    assert_eq!(
        value["cause"],
        "The parameter owned name takes ownership of its argument."
    );
}

#[test]
fn a_constructor_of_a_record_takes_its_values() {
    let value = rejects(
        "record R:\n    ‹field|name›: str\nfn f():\n    word = \"a\"\n    r = R(«word»)\n",
        "M3108",
        &["field"],
    );
    assert_eq!(value["cause"], "The record stores the argument in name.");
    assert_eq!(value["message"], "Cannot pass word to R without move");
    missing("record R:\n    name: str\nfn f():\n    word = \"a\"\n    r = R(name=«word»)\n");
    missing(
        "record R:\n    a: str\n    b: int\nfn f(s: str, n: int):\n    word = \"a\"\n    r = R(«word», n)\n",
    );
    passes("record R:\n    name: str\nfn f():\n    word = \"a\"\n    r = R(move word)\n");
}

#[test]
fn a_closure_with_a_written_type_says_it_too() {
    missing(
        "fn f():\n    g: fn(owned list[int]) -> unit = fn (owned x: list[int]) -> unit:\n        pass\n    a = [1]\n    g(«a»)\n",
    );
    missing(
        "fn take(owned x: list[int]):\n    pass\nfn f(h: fn(owned list[int]) -> unit):\n    a = [1]\n    h(«a»)\n",
    );
}

#[test]
fn a_fresh_value_a_copy_and_an_insertion_need_no_word() {
    for lines in [
        "keep(\"a\")",
        "keep(\"a\" + \"b\")",
        "word = \"a\"\nkeep(word.copy())\nkeep(word.upper())\nprint(word)",
        "word = \"a\"\nkeep(move word)",
        "keep(move \"a\")",
        "all: list[str] = []\nword = \"a\"\nall.append(word)",
        "all: list[str] = []\nword = \"a\"\nall.insert(0, word)",
        "all = [\"x\"]\nword = \"a\"\n_ = all.replace(0, word)",
        "all: list[str] = []\nmore = [\"a\"]\nall.extend(more)",
        "d: dict[str, str] = {}\nk = \"a\"\nv = \"b\"\nd[k] = v",
        "word = \"a\"\nlist_of = [word]\nprint(list_of)",
        "word = \"a\"\nother = word\nprint(other)",
        "word = \"a\"\ndrop(word)",
        "pair = (\"a\", 1)\nkeep(pair[0].copy())",
    ] {
        passes(&function(lines));
    }
    passes(
        "fn make() -> str:\n    return \"a\"\nfn keep(owned s: str):\n    pass\nfn f():\n    keep(make())\n    keep(move make())\n",
    );
    passes("fn dup(owned n: int):\n    pass\nfn f():\n    n = 1\n    dup(n)\n    print(n)\n");
}

#[test]
fn move_ends_the_value_also_where_it_is_only_read() {
    let value = rejects(
        &function("x = \"a\"\nprint(move ‹moved|x›)\nprint(«x»)"),
        "M3101",
        &["moved"],
    );
    assert_eq!(value["message"], "Cannot use x after it was moved");
    passes(&function("word = \"a\"\nprint(move word)"));
}

#[test]
fn each_missing_word_has_its_own_edit() {
    let source = function("a = \"a\"\nb = \"b\"\nkeep(a)\nkeep(b)");
    let (_, values) = report(&source, 2);
    assert!(values.iter().all(|value| value["code"] == "M3108"));
    report(&edited(&source, &values), 0);
}

#[test]
fn no_other_help_has_an_edit() {
    let source = "fn f(n: int):\n    n = 2\n    a = [1]\n    b = a\n    print(a)\n";
    let (_, values) = report(source, 2);
    for value in &values {
        for item in value["help"].as_array().unwrap() {
            assert_eq!(item["edits"], json!([]), "{value}");
        }
        assert_ne!(value["code"], "M3108");
    }
    let value = rejects(
        "fn f(‹parameter|count›: int):\n    «count» += 1\n",
        "M3106",
        &["parameter"],
    );
    assert_eq!(help(&value).len(), 3);
    says(
        &value,
        "Cannot change parameter count",
        "The declaration does not say how f may change count.",
        &[
            "Use write count to change the caller's value.",
            "Use copy count to change only a local copy.",
            "Use owned count to give f its own value.",
        ],
    );
}
