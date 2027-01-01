//! The comma that the layout adds counts in the line where it stands, and not in another one
//! (1.N3).
//! @spec FR-1

mod formatting;
mod support;

use formatting::{formatted, formatted_inside};

const NAME: &str = "name_of_the_students";

/// Formats `X = f(first, element)` over several lines, with and without the last comma.
fn second_element(first: &str, element: &str) -> String {
    let [with, without] = [",", ""]
        .map(|comma| formatted(&format!("X = f(\n    {first},\n    {element}{comma}\n)\n")));
    assert_eq!(with, without, "the comma changes the layout of\n{element}");
    with
}

#[test]
fn the_comma_stands_in_the_last_line_of_a_string() {
    // 4 columns of indentation, the name, ` + ` and the quotes: 100 columns in the first line.
    let first_line = "s".repeat(100 - 4 - NAME.len() - 3 - 3);
    assert_eq!(
        second_element("first", &format!("{NAME} + \"\"\"{first_line}\nend\"\"\"")),
        format!("X = f(\n    first,\n    {NAME} + \"\"\"{first_line}\nend\"\"\",\n)\n")
    );
    assert_eq!(
        second_element("first", &format!("{NAME} + \"\"\"{first_line}s\nend\"\"\"")),
        format!("X = f(\n    first,\n    {NAME}\n        + \"\"\"{first_line}s\nend\"\"\",\n)\n")
    );
}

#[test]
fn a_bracket_with_a_string_of_100_columns_stays_joined() {
    let first_line = "s".repeat(100 - "X = f(".len() - NAME.len() - 3 - 3);
    let text = format!("X = f({NAME} + \"\"\"{first_line}\nend\"\"\")\n");
    assert_eq!(formatted(&text), text);
    assert_eq!(
        formatted(&format!("X = f({NAME} + \"\"\"{first_line}s\nend\"\"\")\n")),
        format!("X = f(\n    {NAME} + \"\"\"{first_line}s\nend\"\"\",\n)\n")
    );
}

#[test]
fn a_last_line_of_100_columns_with_its_comma_stays() {
    // So long that the bracket cannot be joined.
    let first = "a".repeat(90);
    // The quotes, ` + `, the name and the comma.
    let last_line = "e".repeat(100 - 3 - 3 - NAME.len() - 1);
    let element = format!("\"\"\"s\n{last_line}\"\"\" + {NAME}");
    assert_eq!(
        second_element(&first, &element),
        format!("X = f(\n    {first},\n    {element},\n)\n")
    );
    assert_eq!(
        second_element(&first, &format!("\"\"\"s\n{last_line}e\"\"\" + {NAME}")),
        format!("X = f(\n    {first},\n    \"\"\"s\n{last_line}e\"\"\"\n        + {NAME},\n)\n")
    );
}

/// `(k=b)` is a tuple with and without its comma, so the comma says nothing.
#[test]
fn the_comma_of_a_named_item_in_a_pattern_does_not_disturb_the_width() {
    for length in 60..=100 {
        let [with, without] = [",", ""].map(|comma| {
            formatted_inside(&format!(
                "match x:\n    case P((k=b{comma} # c\n    ) | {}):\n        pass",
                "c".repeat(length)
            ))
        });
        assert_eq!(with, without, "with {length} letters");
    }
}
