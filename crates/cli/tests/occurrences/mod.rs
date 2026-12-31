//! Check canonical types at each marked occurrence independently of the CLI.
#![allow(dead_code)]
use crate::semantics::{Example, FILE};
use report::Source;

pub fn types(marked: &str, expected: &[&str]) {
    lookup(marked, expected, &[]);
}

pub fn lookup(marked: &str, expected: &[&str], errors: &[&str]) {
    let example = Example::new(marked);
    let source = Source::new(FILE, &example.source);
    let parsed = syntax::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture: {marked}");
    let checked = check::check(&source, &parsed);
    let codes: Vec<_> = checked.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, errors, "{marked}");
    assert_eq!(example.primary.len(), expected.len());
    for (range, ty) in example.primary.iter().zip(expected) {
        for offset in range.clone() {
            assert_eq!(
                checked.type_at(offset as u32),
                (!ty.is_empty()).then_some(*ty),
                "{marked} at {offset}"
            );
        }
        if example.source[range.end..].starts_with(char::is_whitespace) {
            assert_eq!(checked.type_at(range.end as u32), None, "{marked}");
        }
    }
    assert_eq!(checked.type_at(example.source.len() as u32), None);
}
