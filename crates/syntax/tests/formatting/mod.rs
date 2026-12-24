//! What the tests of the formatter share.
#![allow(dead_code)] // each test uses its own part

use crate::support::{in_function, parsed, problems};
use syntax::format;

/// Formats, and checks that the meaning stays and that formatting again changes nothing.
pub fn formatted(text: &str) -> String {
    let once = format(&parsed(text)).unwrap_or_else(|| panic!("{:?} in\n{text}", problems(text)));
    let twice = format(&parsed(&once));
    assert_eq!(twice.as_deref(), Some(&once[..]), "not stable for\n{text}");
    assert_eq!(meaning(&once), meaning(text), "\n{text}\nbecame\n{once}");
    once
}

/// The outline, and the marked text of each warning. A comma before a closing bracket counts only
/// through its node: `(a,)` is a `Tuple` and `(a)` is none.
fn meaning(text: &str) -> (String, Vec<String>) {
    let text = &text.replace("\r\n", "\n");
    let parsed = parsed(text);
    let mut outline = format!("{:?}", parsed.tree);
    for close in [" )", " ]", " }"] {
        outline = outline.replace(&format!(" ,{close}"), close);
    }
    let warnings = parsed.diagnostics.iter().map(|warning| {
        let span = warning.span.as_ref().unwrap();
        let marked = &text[span.start as usize..span.end as usize];
        format!("{} {marked}", warning.code)
    });
    (outline, warnings.collect())
}

/// The same for lines in a function.
pub fn formatted_inside(text: &str) -> String {
    let out = formatted(&in_function(text));
    let body = out.strip_prefix("fn sample():\n").unwrap();
    body.lines()
        .map(|line| line.strip_prefix("    ").unwrap_or(line).to_string() + "\n")
        .collect()
}
