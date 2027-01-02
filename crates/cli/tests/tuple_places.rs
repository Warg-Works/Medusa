//! M4.7.1: an index from the end of a tuple names the same part as one from the start (1.3, 3.6).
//! @spec FR-11, NFR-2
mod ownership;
mod semantics;
mod support;

use ownership::{messages, passes, rejects};
use report::Source;

fn function(lines: &str) -> String {
    let mut source = String::from("fn f():\n    t = (\"x\", \"y\")\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}

/// The owners of each exit that has any, of a program without a message. Each one is live.
fn left_at_the_exits(source: &str) -> Vec<Vec<String>> {
    passes(source);
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    let checked = check::check(&file, &parsed);
    checked
        .exits()
        .into_iter()
        .filter(|exit| !exit.owners.is_empty())
        .map(|exit| {
            exit.owners
                .into_iter()
                .map(|(_, place, state)| {
                    assert_eq!(state, "live", "{place} in\n{source}");
                    place.to_string()
                })
                .collect()
        })
        .collect()
}

#[test]
fn a_part_taken_from_the_end_is_missing_from_the_start() {
    for using in ["print(«t[1]»)", "b = «t[1]»"] {
        let value = rejects(
            &function(&format!("a = ‹moved|t[-1]›\n{using}")),
            "M3101",
            &["moved"],
        );
        assert_eq!(value["message"], "Cannot use t[1] after it was moved");
    }
}

#[test]
fn a_part_taken_from_the_start_is_missing_from_the_end() {
    for using in ["print(«t[-1]»)", "b = «t[-1]»"] {
        let value = rejects(
            &function(&format!("a = ‹moved|t[1]›\n{using}")),
            "M3101",
            &["moved"],
        );
        assert_eq!(value["message"], "Cannot use t[-1] after it was moved");
    }
}

#[test]
fn the_first_part_has_both_names_too() {
    messages(&function("a = t[-2]\nprint(t[0])"), &[("M3101", 4, "t[0]")]);
    messages(
        &function("a = t[0]\nprint(t[-2])"),
        &[("M3101", 4, "t[-2]")],
    );
    // The other part is not touched, under either name.
    passes(&function("a = t[-1]\nprint(t[0])\nprint(t[-2])"));
    passes(&function("a = t[-1]\nb = t[-2]"));
}

#[test]
fn a_new_value_under_the_other_name_restores_the_tuple() {
    for (take, give) in [("t[-1]", "t[1]"), ("t[1]", "t[-1]")] {
        let source = function(&format!("a = {take}\n{give} = \"z\"\nu = t"));
        // Nothing ends at the assignment: the old value went to `a`.
        assert_eq!(left_at_the_exits(&source), [["u", "a"]], "{source}");
    }
}

#[test]
fn only_the_part_that_is_left_is_cleaned_up() {
    for take in ["t[-1]", "t[1]"] {
        let source = function(&format!("a = {take}\nprint(a)"));
        assert_eq!(left_at_the_exits(&source), [["a", "t[0]"]], "{source}");
    }
    let source = function("a = t[-2]\nprint(a)");
    assert_eq!(left_at_the_exits(&source), [["a", "t[1]"]], "{source}");
}

#[test]
fn an_inner_tuple_has_both_names_too() {
    messages(
        "fn f():\n    t = ((\"x\", \"y\"), \"z\")\n    a = t[-2][-1]\n    print(t[0][1])\n",
        &[("M3101", 4, "t[0][1]")],
    );
    passes(
        "fn f():\n    t = ((\"x\", \"y\"), \"z\")\n    a = t[-2][-1]\n    t[0][1] = \"w\"\n    u = t\n",
    );
}
