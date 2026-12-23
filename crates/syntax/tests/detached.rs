//! Formatting neither attaches nor detaches documentation (1.12, 1.N3, D-30).
//! `formatted` compares the outline and the warnings before and after.
//! @spec FR-1

mod formatting;
mod support;

use formatting::formatted;
use support::problems;

#[test]
fn documentation_before_an_empty_line_stays_detached() {
    for text in [
        // The example of the review of M2.
        "record Student:\n    $[ One student of the course. ]$\n\n    id: u32\n",
        "enum Level:\n    $[ How far. ]$\n\n    LOW = 1\n",
        "component Counter:\n    public:\n        $[ The count. ]$\n\n        count: u32\n",
        "trait Shape:\n    $[ The area. ]$\n\n    fn area() -> f32\n",
        "$[ The file. ]$\n\nfn main():\n    pass\n",
        // A comment does not attach it.
        "record Student:\n    $[ a ]$\n    # b\n\n    id: u32\n",
        "record Student:\n    $[ a ]$\n\n    # b\n    id: u32\n",
        // The next documentation belongs to the member.
        "record Student:\n    $[ a ]$\n\n    $[ b ]$\n    id: u32\n",
    ] {
        assert_eq!(formatted(text), text);
        let [warning] = &problems(text)[..] else {
            panic!("{:?} in\n{text}", problems(text));
        };
        assert!(warning.starts_with("M1014"), "{warning}");
    }
}

#[test]
fn the_empty_line_at_the_start_of_the_block_still_goes() {
    assert_eq!(
        formatted("record Student:\n\n\n    $[ a ]$\n\n\n    id: u32\n"),
        "record Student:\n    $[ a ]$\n\n    id: u32\n"
    );
    assert_eq!(
        formatted("record Student:\n\n    # b\n\n    $[ a ]$\n    id: u32\n"),
        "record Student:\n    # b\n\n    $[ a ]$\n    id: u32\n"
    );
}

/// Documentation, comments and empty lines in every order before a declaration.
#[test]
fn no_order_of_lines_changes_what_documentation_belongs_to() {
    const LINES: [&str; 4] = ["", "# note", "$[ a ]$", "$[\n  b\n]$"];
    const PLACES: [&str; 8] = [
        "@X = 1\n",
        "@fn f():\n    pass\n",
        "fn g():\n    pass\n@X = 1\n",
        "X = 1\n@@test\nfn f():\n    pass\n",
        "record R:\n@    a: int\n",
        "record R:\n    a: int\n@    b: int\n",
        "enum E:\n@    A = 1\n@    B(a: int)\n",
        "component C:\n    a: int\n    public:\n@        fn f():\n            pass\n",
    ];
    for place in PLACES {
        for number in 0..4_usize.pow(4) {
            let lines: Vec<&str> = (0..4)
                .map(|at| LINES[number / 4_usize.pow(at) % 4])
                .collect();
            let mut text = String::new();
            for part in place.split_inclusive('\n') {
                if let Some(line) = part.strip_prefix('@')
                    && !line.starts_with("test")
                {
                    let deep = &line[..line.len() - line.trim_start().len()];
                    for line in lines.iter().flat_map(|line| line.split('\n')) {
                        if !line.is_empty() {
                            text += deep;
                        }
                        text += line;
                        text.push('\n');
                    }
                    text += line;
                } else {
                    text += part;
                }
            }
            formatted(&text);
        }
    }
}
