//! M27.5.4: an item without a type is never refused for what it lacks (D-43, D-47).
//! @spec FR-3, NFR-2
mod every;
mod semantics;
mod support;
mod written;
use every::{Cases, answer};
use written::{answers, function};

/// A member that no type of an item has, read, called and written.
const MEMBERS: [&str; 3] = ["_ = §.nope", "_ = §.nope()", "§.nope = 1"];

/// Each member of an item of `x` that is read by an index and by a loop.
fn member_uses() -> Vec<String> {
    let mut all = Vec::new();
    for member in MEMBERS {
        all.push(member.replace('§', "x[0]"));
        all.push(format!("for a in x:\n    {}", member.replace('§', "a")));
    }
    all
}

/// No message shows `?` as the whole of a type. Inside brackets it stays, as in `list[?]`.
fn names_no_bare_type(source: &str) {
    for (_, _, words) in answer(source).messages {
        let outside = words.replace("[?]", "").replace(", ?]", "");
        assert!(!outside.contains(" ?"), "{words}\n{source}");
    }
}

#[test]
fn a_member_of_an_item_without_a_type_asks_for_it() {
    let mut cases = Cases::default();
    for used in member_uses() {
        cases.case(used.replace('\n', "; "), || {
            let source = function(&format!("x = []\n{used}"));
            names_no_bare_type(&source);
            let found = answer(&source);
            assert_eq!(found.codes(), ["M2007"], "{:?}\n{source}", found.messages);
            assert_eq!(&source[found.messages[0].1.clone()], "x", "{source}");
            assert_eq!(found.messages[0].2, "Cannot infer the element type of x");
        });
    }
    cases.finish();
}

#[test]
fn a_type_that_is_found_judges_the_member() {
    let mut cases = Cases::default();
    for used in member_uses() {
        let lines = format!("x = []\n{used}\nx.append(1)");
        cases.case(lines.replace('\n', "; "), || {
            answers(&lines, &[("x", "list[int]")], &["M2009"]);
            let found = answer(&function(&lines));
            assert!(found.messages[0].2.contains("i64"), "{:?}", found.messages);
        });
    }
    cases.finish();
}

#[test]
fn an_item_of_an_inner_value_is_not_named_by_a_question_mark() {
    let mut cases = Cases::default();
    for lines in [
        "x = [[]]\n_ = x[0][0].nope",
        "x = ([], 1)\n_ = x[0][0].nope",
        "v = {1: []}\n_ = v[1][0].nope()",
        "x = [[]]\nfor a in x:\n    for b in a:\n        _ = b.nope",
    ] {
        cases.case(lines.replace('\n', "; "), || {
            let source = function(lines);
            names_no_bare_type(&source);
            assert_eq!(answer(&source).codes(), ["M2007"], "{source}");
        });
    }
    cases.finish();
}

#[test]
fn a_list_of_unknown_items_keeps_its_name() {
    let source = function("x = [[]]\n_ = x[0].nope");
    let found = answer(&source);
    assert!(found.codes().contains(&"M2009"), "{:?}", found.messages);
    assert!(
        found.messages.iter().any(|one| one.2.contains("list[?]")),
        "{:?}",
        found.messages
    );
}

/// R11 is no fault: the wrong index has the one message, as with a written type.
#[test]
fn a_wrong_index_has_the_one_message() {
    let mut cases = Cases::default();
    for lines in [
        "x = []\nd[x[0]] = \"a\"\nx.append(\"b\")",
        "x: list[str] = []\nd[x[0]] = \"a\"\nx.append(\"b\")",
        "x: list[str] = []\nd[\"b\"] = \"a\"",
    ] {
        cases.case(lines.replace('\n', "; "), || {
            let source = function(lines);
            assert_eq!(answer(&source).codes(), ["M2018"], "{source}");
        });
    }
    cases.finish();
}
