//! A comment line before an operator of a broken element stands as deep as this operator (1.N3).
//! @spec FR-1

mod formatting;
mod support;

use formatting::formatted_inside;

const PARTS: [&str; 4] = [
    "student.has_paid_every_fee_of_the_year",
    "student.has_passed_the_entrance_examination",
    "student.is_enrolled",
    "student.is_present",
];

/// The element with a comment before one of its operators, and each new line `depth` deep.
fn element(at: usize, comment: &str, depth: usize) -> String {
    let mut text = PARTS[0].to_string();
    for (index, part) in PARTS.iter().enumerate().skip(1) {
        let start = format!("\n{}", " ".repeat(depth));
        if index == at {
            for line in comment.lines() {
                text += &format!("{start}{line}");
            }
        }
        text += &format!("{start}and {part}");
    }
    text
}

#[test]
fn it_stands_as_deep_as_its_operator() {
    for at in 1..PARTS.len() {
        for comment in ["# a", "# a\n# b"] {
            // The source has its lines at another depth.
            let source = element(at, comment, 2);
            // The only element: its operators do not go deeper.
            assert_eq!(
                formatted_inside(&format!("x = f(\n    {source},\n)")),
                format!("x = f(\n    {},\n)\n", element(at, comment, 4)),
            );
            // One of several: they do, wherever it stands.
            let deeper = element(at, comment, 8);
            assert_eq!(
                formatted_inside(&format!("x = f(\n    id,\n    {source},\n)")),
                format!("x = f(\n    id,\n    {deeper},\n)\n"),
            );
            assert_eq!(
                formatted_inside(&format!("x = [\n    {source},\n    id,\n]")),
                format!("x = [\n    {deeper},\n    id,\n]\n"),
            );
        }
    }
}

#[test]
fn a_comment_at_the_end_of_the_line_above_stays_there() {
    let [a, b, ..] = PARTS;
    assert_eq!(
        formatted_inside(&format!(
            "x = f(\n    id,\n    {a} # end\n    # own\n    and {b} and {b},\n)"
        )),
        format!(
            "x = f(\n    id,\n    {a}  # end\n        # own\n        and {b}\n        and {b},\n)\n"
        ),
    );
}

#[test]
fn it_also_holds_for_a_choice() {
    let [a, b, c, _] = PARTS;
    assert_eq!(
        formatted_inside(&format!(
            "x = f(\n    id,\n    {a}\n    # when\n    if {b}\n    # or\n    else {c},\n)"
        )),
        format!(
            "x = f(\n    id,\n    {a}\n        # when\n        if {b}\n        # or\n        else {c},\n)\n"
        ),
    );
}
