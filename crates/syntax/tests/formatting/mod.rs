//! What the tests of the formatter share.
#![allow(dead_code)] // each test uses its own part

use crate::support::{in_function, parsed, problems};
use syntax::format;

/// Formats, and checks that formatting again changes nothing.
pub fn formatted(text: &str) -> String {
    let once = format(&parsed(text)).unwrap_or_else(|| panic!("{:?} in\n{text}", problems(text)));
    let twice = format(&parsed(&once));
    assert_eq!(twice.as_deref(), Some(&once[..]), "not stable for\n{text}");
    once
}

/// The same for lines in a function.
pub fn formatted_inside(text: &str) -> String {
    let out = formatted(&in_function(text));
    let body = out.strip_prefix("fn sample():\n").unwrap();
    body.lines()
        .map(|line| line.strip_prefix("    ").unwrap_or(line).to_string() + "\n")
        .collect()
}
