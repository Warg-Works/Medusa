//! One mistake gives one message, and everything around it is still read (D-16).
//! @spec FR-1, NFR-2

mod support;

use std::time::{Duration, Instant};
use support::{message, parsed, problems, problems_inside, random_texts, samples};

fn tree(text: &str) -> String {
    format!("{:?}", parsed(text).tree)
}

#[test]
fn a_mistake_in_a_line_ends_with_the_line() {
    for (line, expected) in [
        ("x = 1 +", "M1012 3:12-3:12"),
        ("x = = 1", "M1012 3:9-3:10"),
        ("x 1", "M1012 3:7-3:8"),
        ("x = f(1 2 3)", "M1012 3:13-3:14"),
        ("x = a.", "M1012 3:11-3:11"),
        ("x = a.1", "M1012 3:11-3:12"),
        ("in = 3", "M1012 3:5-3:7"),
        ("a = {b: 1, c}", "M1012 3:17-3:18"),
        ("return return", "M1012 3:12-3:18"),
        ("defer", "M1012 3:10-3:10"),
        ("x: = 3", "M1012 3:8-3:9"),
        ("elif a:\n        y = 1", "M1012 3:5-3:9"),
        ("if a\n        y = 1", "M1012 3:9-3:9"),
        ("while :\n        y = 1", "M1012 3:11-3:12"),
        ("for a b:\n        y = 1", "M1012 3:11-3:12"),
        ("match a:\n        b = 1", "M1012 4:9-4:10"),
    ] {
        let text =
            format!("fn f():\n    before = 1\n    {line}\n    after = 1\nfn g():\n    pass\n");
        assert_eq!(problems(&text), [expected], "{line}");
        let tree = tree(&text);
        assert!(tree.contains("(Assignment before = 1)"), "{tree}");
        assert!(tree.contains("(Assignment after = 1)"), "{tree}");
        assert!(tree.contains("(Function fn g"), "{tree}");
    }
}

#[test]
fn a_header_without_a_colon_keeps_its_block() {
    let text = "fn f():\n    if a\n        x = 1\n    y = 2\n";
    assert!(message(text).contains(':'));
    let tree = tree(text);
    assert!(tree.contains("(Assignment x = 1)"), "{tree}");
    assert!(tree.contains("(Assignment y = 2)"), "{tree}");
}

#[test]
fn an_unknown_declaration_costs_one_message_with_its_block() {
    let text = "def f(x):\n    y = 1\n    return x\n\nclass A:\n    pass\n\nfn g():\n    pass\n";
    assert_eq!(problems(text), ["M1012 1:1-1:4", "M1012 5:1-5:6"]);
    assert!(message("def f():\n    pass\n").contains("def"));
    assert!(tree(text).contains("(Function fn g"));

    let text = "component C:\n    def f():\n        x = 1\n    a: int\n";
    assert_eq!(problems(text), ["M1012 2:5-2:8"]);
    assert!(tree(text).contains("(Field a : int)"));
}

#[test]
fn mistakes_in_different_lines_are_all_named() {
    assert_eq!(
        problems_inside("a = 1 +\nb = )\nc = 'x\nd = 0x\ne = 1"),
        [
            "M1012 2:12-2:12",
            "M1011 3:9-3:10",
            "M1007 4:9-4:10",
            "M1010 5:9-5:11"
        ]
    );
}

#[test]
fn a_message_says_what_was_expected_and_what_was_found() {
    let said = message("fn f(:\n    pass\n)");
    assert!(!said.is_empty());
    let said = message("fn f():\n    x = 1 +\n");
    assert!(
        said.contains("expression") && said.contains("end of the line"),
        "{said}"
    );
    let said = message("fn 1():\n    pass\n");
    assert!(said.contains("name") && said.contains('1'), "{said}");
}

/// The tokens of a broken file still cover it, and nothing panics.
#[test]
fn any_part_of_a_file_can_be_read() {
    for (_, text) in samples() {
        for end in (0..text.len())
            .step_by(7)
            .filter(|end| text.is_char_boundary(*end))
        {
            let part = &text[..end];
            let length: usize = parsed(part)
                .tree
                .tokens()
                .map(|token| token.text().len())
                .sum();
            assert_eq!(length, end);
        }
    }
}

#[test]
fn any_order_of_tokens_can_be_read() {
    for text in random_texts() {
        let parsed = parsed(&text);
        let read: String = parsed
            .tree
            .tokens()
            .map(|token| token.text().to_string())
            .collect();
        assert_eq!(read, text);
        let _ = format!("{:?}", parsed.tree);
        for diagnostic in &parsed.diagnostics {
            assert!(!diagnostic.text().is_empty());
        }
    }
}

#[test]
fn nesting_has_a_limit_instead_of_a_crash() {
    let nested = |open: &str, close: &str, count: usize| {
        format!("X = {}a{}\n", open.repeat(count), close.repeat(count))
    };
    for (open, close) in [
        ("(", ")"),
        ("[", "]"),
        ("f(", ")"),
        ("a[", "]"),
        ("-", ""),
        ("not ", ""),
        ("$\"{", "}\""),
        ("x => ", ""),
        ("a if b else ", ""),
        ("a ** ", ""),
    ] {
        assert_eq!(problems(&nested(open, close, 40)), [""; 0], "{open}");
        for count in [2_000, 200_000] {
            let found = parsed(&nested(open, close, count)).diagnostics;
            assert_eq!(found.len(), 1, "{open}");
            assert_eq!(found[0].code, "M1013", "{open}");
            assert!(found[0].message.contains("128"), "{}", found[0].message);
        }
    }
    let mut blocks = String::from("fn a():\n");
    for depth in 1..500 {
        blocks += &format!("{}loop:\n", "    ".repeat(depth));
    }
    blocks += &format!("{}pass\nfn b():\n    pass\n", "    ".repeat(500));
    let found = parsed(&blocks).diagnostics;
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].code, "M1013");
    assert!(tree(&blocks).contains("(Function fn b"));
}

#[test]
fn a_long_chain_is_not_deep() {
    for (text, count) in [
        ("a + ", 50_000),
        ("a ?? ", 50_000),
        ("a and ", 50_000),
        ("a < ", 50_000),
    ] {
        assert_eq!(problems(&format!("X = {}a\n", text.repeat(count))), [""; 0]);
    }
    let calls = format!("X = a{}\n", ".b()".repeat(50_000));
    assert_eq!(problems(&calls), [""; 0]);
}

#[test]
fn time_grows_with_the_length_only() {
    // 12 times the text may take 40 times as long, which leaves room for a busy computer.
    let text = |count: usize| {
        let mut out = String::new();
        for number in 0..count {
            out += &format!(
                "fn f{number}(a: int) -> int:\n    x = g(a, [1, 2], $\"{{a}}\")\n    return x\n\n"
            );
        }
        out
    };
    let time = |text: &str| {
        (0..3)
            .map(|_| {
                let start = Instant::now();
                assert!(!parsed(text).has_errors());
                start.elapsed()
            })
            .min()
            .unwrap()
    };
    let (short, long) = (time(&text(1_000)), time(&text(12_000)));
    assert!(
        long < short * 40 + Duration::from_millis(50),
        "{short:?} and {long:?}"
    );
    // The same for brackets and strings that are never closed.
    for part in ["(", "$\"{", "\"a\n", "#[", "$[ ", "f(\n"] {
        let (short, long) = (part.repeat(2_000), part.repeat(24_000));
        let time = |text: &str| {
            let start = Instant::now();
            assert!(parsed(text).has_errors());
            start.elapsed()
        };
        let (short, long) = (time(&short), time(&long));
        assert!(
            long < short * 60 + Duration::from_millis(200),
            "{part:?}: {short:?} and {long:?}"
        );
    }
}
