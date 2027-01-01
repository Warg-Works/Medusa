//! The flow graph keeps the final type of each operation and marks each that can fail.
//! @spec FR-3, FR-4
mod semantics;
mod support;
use report::Source;
use semantics::{Example, FILE};
use std::ops::Range;

const KINDS: [&str; 6] = ["evaluate", "declare", "assign", "retype", "write", "guard"];

/// An operation of the graph: its source, its kind and its type.
type Operation = (Range<usize>, &'static str, Option<String>);

/// The operations of a program that gets no message and leaves nothing undecided,
/// each with a type that agrees with `type_at` at a name or literal.
fn operations(text: &str) -> Vec<Operation> {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {text}");
    let checked = check::check(&source, &parsed);
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert!(codes.is_empty(), "{codes:?} in {text}");
    assert!(checked.undecided().is_empty(), "undecided in {text}");
    let operations: Vec<Operation> = checked
        .operations()
        .into_iter()
        .map(|o| (o.range.start as usize..o.range.end as usize, o.kind, o.ty))
        .collect();
    for (range, kind, ty) in &operations {
        let part = &text[range.clone()];
        assert!(KINDS.contains(kind), "{kind} in {text}");
        assert!(ty.is_some(), "no type for {kind} of {part:?} in {text}");
        let word = !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '_');
        if word && *kind != "guard" {
            if let Some(found) = checked.type_at(range.start as u32) {
                assert_eq!(ty.as_deref(), Some(found), "{kind} of {part:?} in {text}");
            }
        }
    }
    operations
}

/// The types of the operations of one kind, in the order of the graph.
fn types_of(operations: &[Operation], kind: &str) -> Vec<String> {
    operations
        .iter()
        .filter(|(_, found, _)| *found == kind)
        .map(|(_, _, ty)| ty.clone().unwrap())
        .collect()
}

#[test]
fn what_was_open_has_its_type_everywhere() {
    let found = operations(
        "fn f(c: bool):\n    x = []\n    y = x[0]\n    x.append(1)\n    (a, b) = (1, y)\n",
    );
    assert_eq!(
        types_of(&found, "declare"),
        ["list[i64]", "i64", "i64", "i64"]
    );
}

#[test]
fn evidence_before_after_in_a_branch_and_in_a_loop_types_each_operation() {
    for lines in [
        "x = []\nx.append(1)\ny = x[0]\ny += 2\nx[0] = y",
        "x = []\ny = x[0]\ny += 2\nx[0] = y\nx.append(1)",
        "x = []\ny = x[0]\nif c:\n    y = x[0] + 1\n    x.append(1)",
        "x = []\nfor i in 0 to 3:\n    y = x[0]\n    x[0] = y\nx.append(1)",
        "x = []\nwhile c:\n    y = x[0]\n    y += x[0]\n    x.append(1)",
        "x = []\nfor a in x:\n    b = a\nx.append(1)",
        "x = []\nz = [y for y in x]\nx.append(1)",
    ] {
        let mut source = String::from("fn f(c: bool):\n");
        for line in lines.lines() {
            source.push_str(&format!("    {line}\n"));
        }
        let found = operations(&source);
        assert!(!types_of(&found, "declare").is_empty(), "{source}");
    }
}

#[test]
fn a_literal_has_the_type_that_it_got_in_the_end() {
    for (marked, ty) in [
        ("fn f():\n    x: f32 = «1.5»\n", "f32"),
        ("fn f():\n    y: u8 = («5»)\n", "u8"),
        ("fn f():\n    c: char = «\"a\"»\n", "char"),
        (
            "fn f():\n    x = []\n    x.append(u8(1))\n    x.append(«5»)\n",
            "u8",
        ),
        (
            "fn f():\n    x = []\n    x.append(«5»)\n    x.append(u8(1))\n",
            "u8",
        ),
    ] {
        let example = Example::new(marked);
        let literal = example.primary[0].clone();
        let found: Vec<_> = operations(&example.source)
            .into_iter()
            .filter(|(range, _, _)| *range == literal)
            .collect();
        assert!(
            !found.is_empty(),
            "no operation for the literal of {marked}"
        );
        for (_, kind, got) in found {
            assert_eq!(got.as_deref(), Some(ty), "{kind} in {marked}");
        }
    }
}

/// The guards of a function with these parameters and this one line.
fn guards(marked: &str) -> (Example, Vec<Operation>) {
    let example = Example::new(&format!(
        "fn f(a: int, b: int, n: u8, xs: list[u8]):\n    {marked}\n"
    ));
    let found = operations(&example.source)
        .into_iter()
        .filter(|(_, kind, _)| *kind == "guard")
        .collect();
    (example, found)
}

#[test]
fn an_operation_that_can_fail_leaves_a_guard() {
    for (marked, ty) in [
        ("_ = a «//» b", "i64"),
        ("_ = a «%» b", "i64"),
        ("_ = «u8»(a)", "u8"),
        ("_ = a «+» b", "i64"),
        ("_ = a «<<» b", "i64"),
    ] {
        let (example, found) = guards(marked);
        assert_eq!(found.len(), 1, "{found:?} in {marked}");
        assert_eq!(found[0].0, example.primary[0], "{marked}");
        assert_eq!(found[0].2.as_deref(), Some(ty), "{marked}");
    }
}

#[test]
fn an_index_leaves_a_guard() {
    for marked in ["_ = «xs[a]»", "_ = «xs[0]»"] {
        let (example, found) = guards(marked);
        let whole = &example.primary[0];
        assert_eq!(found.len(), 1, "{found:?} in {marked}");
        assert!(
            found[0].0.start >= whole.start && found[0].0.end <= whole.end,
            "{found:?} in {marked}"
        );
        assert_eq!(found[0].2.as_deref(), Some("u8"), "{marked}");
    }
}

#[test]
fn a_known_operation_that_is_right_leaves_none() {
    for marked in [
        "_ = 6 // 2",
        "_ = 7 % 2",
        "_ = u8(5)",
        "_ = 1 + 2",
        "_ = 1 << 2",
        "_ = a == b",
    ] {
        let (_, found) = guards(marked);
        assert_eq!(found, [], "{marked}");
    }
}

#[test]
fn a_guard_of_an_open_operation_has_its_type() {
    let found = operations("fn f(b: int):\n    x = []\n    _ = x[0] // b\n    x.append(1)\n");
    let guards = types_of(&found, "guard");
    assert!(
        !guards.is_empty() && guards.iter().all(|t| t == "i64"),
        "{guards:?}"
    );
}
