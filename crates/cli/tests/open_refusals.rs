//! M26.19.1: a place that no list fits says so, and asks for no annotation.
//! @spec FR-3, NFR-2
mod every;
mod open_uses;
mod semantics;
mod support;
use every::{Cases, answer, at_line};
use open_uses::{ITEMS, USES, VALUES, Value, program};

/// The codes in order, and each with its line.
fn codes(source: &str) -> (Vec<&'static str>, Vec<(&'static str, usize)>) {
    let found = answer(source);
    assert!(!found.modules().contains("none"), "{:?}", found.undecided);
    let mut lines: Vec<_> = found
        .messages
        .iter()
        .map(|(code, range, _)| (*code, at_line(source, range.start).0))
        .collect();
    lines.sort();
    (lines.iter().map(|(code, _)| *code).collect(), lines)
}

/// Each program without evidence against the same one with each type written down.
fn without_evidence(value: &Value) {
    let mut cases = Cases::default();
    for one in USES {
        let open = program(&format!("v = {}", value.literal), one, "");
        cases.case(&open, || {
            let written: Vec<_> = ITEMS
                .iter()
                .map(|item| {
                    let ty = value.ty.replace('§', item);
                    codes(&program(&format!("v: {ty} = {}", value.literal), one, "")).0
                })
                .collect();
            let fits = written.iter().any(Vec::is_empty);
            // The value in a variable, and the literal in each place of its name.
            let mut forms = vec![open.clone()];
            let literal = replaced(one.0, value.literal);
            if let Some(lines) = literal {
                forms.push(program("", (&lines, one.1), ""));
            }
            for source in forms {
                let found = codes(&source).0;
                if fits {
                    assert!(
                        !found.is_empty() && found.iter().all(|code| *code == "M2007"),
                        "some item type fits, found {found:?} in\n{source}"
                    );
                } else {
                    assert!(
                        written.contains(&found),
                        "no item type fits, found {found:?}, written {:?} in\n{source}",
                        written[0]
                    );
                }
            }
        });
    }
    cases.finish();
}

/// `v` replaced by the literal, where the lines can hold a literal in place of the name.
fn replaced(lines: &str, literal: &str) -> Option<String> {
    if lines.starts_with("d[v]") || lines.contains("v += ") {
        return None;
    }
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut out = String::new();
    let mut before = None;
    let mut chars = lines.chars().peekable();
    while let Some(c) = chars.next() {
        if c == 'v' && !word(before) && !word(chars.peek().copied()) {
            out.push_str(literal);
        } else {
            out.push(c);
        }
        before = Some(c);
    }
    (out != lines).then_some(out)
}

/// With evidence after the use, the value answers like the written type.
fn with_evidence(value: &Value) {
    let mut cases = Cases::default();
    for one in USES {
        // These give the first evidence themselves, so the later line meets it.
        if matches!(one.0, "v.append()" | "_ = v[0][0]") {
            continue;
        }
        for (evidence, item) in value.evidence {
            let open = program(&format!("v = {}", value.literal), one, evidence);
            let ty = value.ty.replace('§', item);
            let written = program(&format!("v: {ty} = {}", value.literal), one, evidence);
            // A result ends the function, and no later line gives evidence then.
            if !one.1.is_empty() {
                continue;
            }
            cases.case(&open, || {
                assert_eq!(codes(&open).1, codes(&written).1, "{written}");
            });
        }
    }
    cases.finish();
}

#[test]
fn an_empty_list_without_evidence() {
    without_evidence(&VALUES[0]);
}

#[test]
fn a_list_of_an_empty_list_without_evidence() {
    without_evidence(&VALUES[1]);
}

#[test]
fn a_tuple_with_an_empty_list_without_evidence() {
    without_evidence(&VALUES[2]);
}

#[test]
fn a_dictionary_with_an_empty_list_without_evidence() {
    without_evidence(&VALUES[3]);
}

#[test]
fn a_list_of_a_tuple_with_an_empty_list_without_evidence() {
    without_evidence(&VALUES[4]);
}

#[test]
fn an_empty_list_with_later_evidence() {
    with_evidence(&VALUES[0]);
}

#[test]
fn a_list_of_an_empty_list_with_later_evidence() {
    with_evidence(&VALUES[1]);
}

#[test]
fn a_tuple_and_a_dictionary_with_later_evidence() {
    with_evidence(&VALUES[2]);
    with_evidence(&VALUES[3]);
}

#[test]
fn places_that_want_a_list_of_lists_still_fit_one() {
    let mut cases = Cases::default();
    for source in [
        "fn f(dd: list[list[int]]):\n    x = []\n    _ = x == dd\n",
        "fn f(d: list[int]):\n    x = []\n    _ = x == d\n",
        "fn f(d: list[int]):\n    x = []\n    x.append(d)\n    _ = d in x\n",
        "fn f():\n    x = []\n    x.append(1)\n    _ = 1 in x\n",
    ] {
        cases.case(source, || assert_eq!(codes(source).0, [""; 0]));
    }
    for source in [
        "fn f(d: list[int]):\n    _ = d in []\n",
        "fn f(d: list[int]):\n    x = []\n    _ = d in x\n",
    ] {
        cases.case(source, || assert_eq!(codes(source).0, ["M2007"]));
    }
    cases.finish();
}
