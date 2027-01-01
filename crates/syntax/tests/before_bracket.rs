//! The part of a line before a bracket that breaks is measured with this bracket (1.N3).
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};

const LAST: &str = "the_last_argument_of_the_call";

/// A name so long that `before`, the name and `after` have `columns` columns.
fn name(before: &str, after: &str, columns: usize) -> String {
    "b".repeat(columns - before.len() - after.len())
}

#[test]
fn a_line_of_100_columns_with_its_bracket_stays() {
    let b = name("X = f(aa) + ", "(", 100);
    assert_eq!(
        formatted(&format!("X = f(aa) + {b}({LAST})\n")),
        format!("X = f(aa) + {b}(\n    {LAST},\n)\n")
    );
}

#[test]
fn at_101_columns_the_part_before_breaks_too() {
    let b = name("X = f(aa) + ", "(", 101);
    assert_eq!(
        formatted(&format!("X = f(aa) + {b}({LAST})\n")),
        format!("X = f(\n    aa,\n) + {b}(\n    {LAST},\n)\n")
    );
}

#[test]
fn also_for_a_bracket_with_a_space_before_it() {
    let b = name("X = f(aa) + ", " + (", 100);
    assert_eq!(
        formatted(&format!("X = f(aa) + {b} + ({LAST})\n")),
        format!("X = f(aa) + {b} + (\n    {LAST}\n)\n")
    );
    let b = name("X = f(aa) + ", " + (", 101);
    assert_eq!(
        formatted(&format!("X = f(aa) + {b} + ({LAST})\n")),
        format!("X = f(\n    aa,\n) + {b} + (\n    {LAST}\n)\n")
    );
}

#[test]
fn the_indentation_counts() {
    let b = name("    x = f(aa) + ", "(", 100);
    assert_eq!(
        formatted_inside(&format!("x = f(aa) + {b}({LAST})")),
        format!("x = f(aa) + {b}(\n    {LAST},\n)\n")
    );
    let b = name("    x = f(aa) + ", "(", 101);
    assert_eq!(
        formatted_inside(&format!("x = f(aa) + {b}({LAST})")),
        format!("x = f(\n    aa,\n) + {b}(\n    {LAST},\n)\n")
    );
}

#[test]
fn a_part_without_a_bracket_stays_long() {
    let b = name("X = ", "(", 101);
    assert_eq!(
        formatted(&format!("X = {b}({LAST})\n")),
        format!("X = {b}(\n    {LAST},\n)\n")
    );
}
