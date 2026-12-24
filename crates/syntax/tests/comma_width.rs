//! The comma that the layout adds counts for the length of its line, also with a block comment
//! behind it (1.N3).
//! @spec FR-1

mod formatting;
mod support;

use formatting::formatted;

/// Formats `X = f(first, last #[ c ]#)` over several lines, with and without the last comma.
fn last_element(last: &str, comments: &str) -> String {
    let [with, without] = [",", ""].map(|comma| {
        formatted(&format!(
            "X = f(\n    first,\n    {last}{comma}{comments}\n)\n"
        ))
    });
    assert_eq!(with, without, "the comma changes the layout of\n{last}");
    with.strip_prefix("X = f(\n    first,\n")
        .and_then(|rest| rest.strip_suffix(")\n"))
        .unwrap_or_else(|| panic!("{with}"))
        .to_string()
}

#[test]
fn a_line_of_100_columns_with_its_comma_stays() {
    for comments in [" #[ c ]#", " #[ c ]# #[ d ]#"] {
        // 4 columns of indentation, 5 of ` + bb` and 1 of the comma.
        let name = "a".repeat(100 - 4 - 5 - 1 - comments.len());
        let line = format!("    {name} + bb,{comments}\n");
        assert_eq!(line.len(), 101); // with its line end
        assert_eq!(last_element(&format!("{name} + bb"), comments), line);
    }
}

#[test]
fn a_line_of_101_columns_with_its_comma_breaks() {
    for comments in [" #[ c ]#", " #[ c ]# #[ d ]#"] {
        let name = "a".repeat(100 - 4 - 5 - comments.len());
        assert_eq!(
            last_element(&format!("{name} + bb"), comments),
            format!("    {name}\n        + bb,{comments}\n"),
        );
        // `(bb)` is one column shorter than ` + bb`.
        assert_eq!(
            last_element(&format!("{name}a(bb)"), comments),
            format!("    {name}a(\n        bb,\n    ),{comments}\n"),
        );
    }
}
