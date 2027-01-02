//! Ask the checker which places of an accepted program a later module types.
#![allow(dead_code)] // each test uses its own part
use crate::semantics::{Example, FILE};
use report::Source;
use std::ops::Range;

/// Each undecided place of a program that gets no message, as its range and module.
pub fn undecided(text: &str) -> Vec<(Range<usize>, &'static str)> {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {text}");
    let checked = check::types(&source, &parsed);
    let messages: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| (d.code, &d.message))
        .collect();
    assert!(messages.is_empty(), "{messages:?} in {text}");
    checked
        .undecided()
        .iter()
        .map(|place| {
            (
                place.range.start as usize..place.range.end as usize,
                place.module,
            )
        })
        .collect()
}

/// No message, and each «marked» expression is left to `module`.
pub fn later(marked: &str, module: &str) {
    let example = Example::new(marked);
    assert!(!example.primary.is_empty(), "no mark in {marked}");
    let found = undecided(&example.source);
    for range in &example.primary {
        assert!(
            found.contains(&(range.clone(), module)),
            "{:?} not left to {module}: {found:?} in {marked}",
            &example.source[range.clone()]
        );
    }
}

/// No message, and some place of the program is left to one of `modules`.
pub fn waits_for(source: &str, modules: &[&str]) {
    let found = undecided(source);
    assert!(
        found.iter().any(|(_, module)| modules.contains(module)),
        "nothing left to {modules:?}: {found:?} in {source}"
    );
}

/// No message, and no place is left to a later module.
pub fn nothing(source: &str) {
    assert_eq!(undecided(source), [], "{source}");
}
