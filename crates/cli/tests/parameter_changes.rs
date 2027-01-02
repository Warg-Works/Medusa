//! M4.4.1: a parameter without a word cannot be changed.
//! @spec FR-12 (OWN09), NFR-2
mod ownership;
mod semantics;
mod support;

use ownership::{help, passes, rejects, report, says, words};
use serde_json::json;

const DECLARED: &str = "record P:\n    name: str\n    tags: list[str]\n    n: int\nfn bump(write x: list[int]):\n    pass\n";

fn function(params: &str, lines: &str) -> String {
    let mut source = format!("{DECLARED}fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

#[test]
fn the_message_of_a_number_is_the_planned_one() {
    let source = "fn bump(count: int):\n    count += 1\n";
    let (plain, values) = report(source, 1);
    assert_eq!(
        plain,
        "error[M3106]: Cannot change parameter count\n  --> main.dusa:2:5\n   |\n 2 |     count += 1\n   |     ^^^^^\n  parameter  main.dusa:1:9  fn bump(count: int):\n  cause: The declaration does not say how bump may change count.\n  help: Use write count to change the caller's value.\n  help: Use copy count to change only a local copy.\n  help: Use owned count to give bump its own value.\n"
    );
    let place = |line, column, offset, end_column, end_offset| json!({"file":"main.dusa","start":{"line":line,"column":column,"offset":offset},"end":{"line":line,"column":end_column,"offset":end_offset}});
    assert_eq!(
        values[0],
        json!({"schema":1,"kind":"diagnostic","code":"M3106","severity":"error",
            "message":"Cannot change parameter count",
            "cause":"The declaration does not say how bump may change count.",
            "span":place(2, 5, 25, 10, 30),
            "related":[{"label":"parameter","span":place(1, 9, 8, 14, 13)}],
            "help":[{"message":"Use write count to change the caller's value.","edits":[]},
                    {"message":"Use copy count to change only a local copy.","edits":[]},
                    {"message":"Use owned count to give bump its own value.","edits":[]}]})
    );
}

/// M3106 at the «change», with the ‹parameter|…›, offering the words that fit `name`.
fn refused(params: &str, lines: &str, name: &str, copyable: bool) {
    let value = rejects(&function(params, lines), "M3106", &["parameter"]);
    assert_eq!(value["message"], format!("Cannot change parameter {name}"));
    assert_eq!(
        value["cause"],
        format!("The declaration does not say how f may change {name}."),
        "{lines}"
    );
    let helps: Vec<String> = help(&value)
        .into_iter()
        .filter(|line| !line.starts_with("Use a new name"))
        .collect();
    let words: &[&str] = match copyable {
        true => &["write", "copy", "owned"],
        false => &["write", "owned"],
    };
    assert_eq!(helps.len(), words.len(), "{helps:?} for {lines}");
    for (line, word) in helps.iter().zip(words) {
        assert!(
            line.starts_with(&format!("Use {word} {name} to ")),
            "{helps:?} for {lines}"
        );
    }
}

#[test]
fn each_change_of_a_number_is_refused() {
    for change in [
        "«n» = 2",
        "«n» += 1",
        "«n» -= 1",
        "«n» *= 2",
        "«n», m = 1, 2",
    ] {
        refused("‹parameter|n›: int", change, "n", true);
    }
}

#[test]
fn each_change_of_a_list_is_refused() {
    for change in [
        "«xs» = [2]",
        "«xs[0]» = 2",
        "«xs[0]» += 2",
        "«xs».append(1)",
        "«xs».insert(0, 1)",
        "_ = «xs».pop()",
        "_ = «xs».remove(0)",
        "_ = «xs».replace(0, 1)",
        "«xs».swap(0, 1)",
        "«xs».extend([1])",
        "«xs».clear()",
        "«xs».reverse()",
        "«xs».sort()",
        "«xs».reserve(1)",
        "_ = «xs».try_reserve(1)",
        "bump(«xs»)",
        "«xs[0]», m = 1, 2",
    ] {
        refused("‹parameter|xs›: list[int]", change, "xs", false);
    }
    refused(
        "‹parameter|g›: list[list[int]]",
        "«g[0][1]» = 2",
        "g",
        false,
    );
    refused(
        "‹parameter|g›: list[list[int]]",
        "«g[0]».append(1)",
        "g",
        false,
    );
}

#[test]
fn a_text_a_record_and_its_fields_are_refused() {
    for change in ["«text» = \"b\"", "«text» = text.upper()"] {
        refused("‹parameter|text›: str", change, "text", false);
    }
    for change in [
        "«p» = P(\"a\", [\"t\"], 1)",
        "«p.name» = \"b\"",
        "«p.n» = 2",
        "«p.n» += 2",
        "«p.tags».append(\"a\")",
        "«p.tags[0]» = \"a\"",
    ] {
        refused("‹parameter|p›: P", change, "p", false);
    }
    refused("‹parameter|t›: tuple[int, int]", "«t[0]» = 2", "t", true);
}

#[test]
fn the_helps_say_what_each_word_does() {
    let value = rejects(
        &function("‹parameter|items›: list[int]", "«items».append(1)"),
        "M3106",
        &["parameter"],
    );
    assert_eq!(
        help(&value),
        [
            "Use write items to change the caller's value.",
            "Use owned items to take ownership of the caller's list."
        ]
    );
}

#[test]
fn a_new_name_comes_first_for_a_value_made_from_itself() {
    let value = rejects(
        &function("‹parameter|text›: str", "«text» = text.strip()"),
        "M3106",
        &["parameter"],
    );
    let helps = help(&value);
    assert_eq!(helps[0], "Use a new name, as in trimmed = text.strip().");
    assert!(helps.iter().any(|line| line.starts_with("Use write text")));
    assert!(helps.iter().any(|line| line.starts_with("Use owned text")));
    passes(&function(
        "text: str",
        "trimmed = text.strip()\nprint(trimmed)",
    ));
}

#[test]
fn a_public_function_says_the_same() {
    let value = rejects(
        "public fn f(‹parameter|count›: int):\n    «count» += 1\n",
        "M3106",
        &["parameter"],
    );
    assert_eq!(value["message"], "Cannot change parameter count");
    assert_eq!(help(&value).len(), 3);
    let value = rejects(
        "public fn f(‹parameter|xs›: list[int]):\n    «xs».append(1)\n",
        "M3106",
        &["parameter"],
    );
    assert_eq!(help(&value).len(), 2);
}

#[test]
fn read_allows_no_change_and_has_words_of_its_own() {
    let value = rejects(
        &function("read ‹parameter|count›: int", "«count» += 1"),
        "M3106",
        &["parameter"],
    );
    assert_eq!(value["message"], "Cannot change parameter count");
    assert_eq!(
        value["cause"],
        "The parameter read count allows reads but not changes."
    );
    let helps = help(&value);
    assert_eq!(helps.len(), 3, "{helps:?}");
    for (line, word) in helps.iter().zip(["write", "copy", "owned"]) {
        assert!(
            line.starts_with(&format!("Replace read count with {word} count")),
            "{helps:?}"
        );
    }
    let value = rejects(
        &function("read ‹parameter|xs›: list[int]", "«xs».append(1)"),
        "M3106",
        &["parameter"],
    );
    let helps = help(&value);
    assert_eq!(helps.len(), 2, "{helps:?}");
    assert!(helps[0].starts_with("Replace read xs with write xs"));
    assert!(helps[1].starts_with("Replace read xs with owned xs"));
}

#[test]
fn a_written_word_allows_the_change() {
    for word in ["write", "copy", "owned"] {
        passes(&function(
            &format!("{word} n: int"),
            "n = 2\nn += 1\nprint(n)",
        ));
    }
    for word in ["write", "owned"] {
        passes(&function(
            &format!("{word} xs: list[int], {word} p: P"),
            "xs.append(1)\nxs[0] = 2\nxs = [3]\np.n += 1\np.tags.append(\"a\")\np.name = \"b\"",
        ));
    }
    passes(&function(
        "w: slice[write int]",
        "w[0] = 1\nw[1] += 2\nprint(w[0])",
    ));
    // A local of the same name is no parameter.
    passes(&function(
        "n: int, c: bool",
        "if c:\n    n: int = 2\n    n += 1\n    print(n)\nprint(n)",
    ));
}

#[test]
fn reading_a_parameter_needs_no_word() {
    passes(&function(
        "n: int, xs: list[int], p: P, text: str",
        "m = n\nm += 1\ny = xs.copy()\ny.append(n)\nprint(len(p.name) + p.n + xs[0])\nt = text.strip()\nprint(t)",
    ));
}

#[test]
fn a_closure_keeps_the_rules_for_its_own_parameters() {
    let value = rejects(
        &function(
            "",
            "g = fn (‹parameter|n›: int) -> int:\n    «n» += 1\n    return n\n_ = g(1)",
        ),
        "M3106",
        &["parameter"],
    );
    assert_eq!(value["message"], "Cannot change parameter n");
    assert_eq!(
        value["cause"],
        "The declaration does not say how the closure may change n."
    );
    assert_eq!(help(&value).len(), 3);
    passes(&function(
        "",
        "g = fn (copy n: int) -> int:\n    n += 1\n    return n\n_ = g(1)",
    ));
}

#[test]
fn a_variadic_parameter_is_read_only() {
    let value = rejects(
        "fn f(*‹parameter|values›: int):\n    «values[0]» = 1\n",
        "M3106",
        &["parameter"],
    );
    says(
        &value,
        "Cannot change parameter values",
        "Variadic parameter values is read-only.",
        &["Store the result in a new local variable."],
    );
    let said = words(&value);
    assert!(!said.contains("write values"), "{said}");
    passes("fn f(*values: int) -> int:\n    total = sum(values)\n    return total + len(values)\n");
}

/// The case OWN09 of the specification, as `tools/dev.py cases -- OWN09` runs it.
#[test]
fn the_case_of_the_specification_holds() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cases/OWN09/main.dusa");
    let (plain, values) = report(&std::fs::read_to_string(file).unwrap(), 1);
    assert_eq!(values[0]["code"], "M3106");
    for word in ["write count", "copy count", "owned count"] {
        assert!(plain.contains(word), "{plain}");
    }
}
