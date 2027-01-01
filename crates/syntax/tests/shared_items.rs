//! M26.7.1: `shared` and `weak` name a type only where a whole type can stand (Appendix A).
//! @spec FR-1, NFR-2

mod formatting;
mod support;

use formatting::formatted;
use support::problems;

#[test]
fn a_whole_item_of_a_type_list() {
    let mut wrong = Vec::new();
    for item in [
        "shared",
        "weak??",
        "int | shared",
        "(shared)",
        "write(shared)",
        "write(weak?)",
        "write(shared | int)",
    ] {
        let text = format!("alias A = G[{item}]\n");
        let found = problems(&text);
        if !found.is_empty() {
            wrong.push(format!("{item}: {found:?}"));
        } else if formatted(&text) != text {
            wrong.push(format!("{item}: fmt changes it"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Expects one message where the operand is missing, at the `«mark»` of each file.
fn missing_operands(files: &[&str]) {
    let mut wrong = Vec::new();
    for marked in files {
        let text = marked.replace(['«', '»'], "");
        let column = marked.find('«').unwrap() + 1;
        let inside = &marked[marked.find('«').unwrap() + '«'.len_utf8()..];
        let end = column + inside.find('»').unwrap();
        let expected = [format!("M1012 1:{column}-1:{end}")];
        let found = problems(&text);
        if found != expected {
            wrong.push(format!("{text:?}: {found:?} is not {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn behind_an_operator_or_a_prefix_they_are_prefixes() {
    missing_operands(&[
        "X = t[-shared«]»\n",
        "X = t[0 + shared«]»\n",
        "X = t[not shared«]»\n",
        "X = t[shared shared«]»\n",
        "X = t[-weak«]»\n",
        "X = t[0 + weak«]»\n",
        "alias A = G[-shared«]»\n",
        "X = f(shared«)»\n",
        "X = write(shared«,»)\n",
    ]);
}

#[test]
fn before_a_recovery_operator_they_are_prefixes() {
    missing_operands(&["X = t[shared «??» 0]\n", "X = t[weak «??» 0]\n"]);
}

#[test]
fn a_named_argument_makes_no_exception_for_the_comma() {
    assert_eq!(formatted("X = a[write(k=b,)]\n"), "X = a[write(k=b)]\n");
    let text = "X = a[write(\n    k=b  # c\n)]\n";
    let laid = formatted(text);
    assert!(laid.contains("k=b,  # c\n"), "{laid}");
}
