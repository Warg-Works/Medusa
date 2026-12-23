//! The list of codes shows for each code of the front end the message that a user really gets.
//! @spec NFR-2

use report::Source;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use syntax::{MAX_BYTES, decode, parse};
use toml::Table;

/// A small mistake for each code.
const MISTAKES: [(&str, &str); 17] = [
    ("M1003", "X = 1;\n"),
    ("M1004", "fn a():\n\tpass\n"),
    ("M1005", "fn a():\n  pass\n"),
    ("M1006", "fn a():\n"),
    ("M1007", "X = 'a\n"),
    ("M1008", "X = '\\q'\n"),
    ("M1009", "#[ a\n"),
    ("M1010", "X = 0x\n"),
    ("M1011", "X = (1\n"),
    ("M1012", "X = 1 +\n"),
    ("M1013", ""),
    ("M1014", "$[ a ]$\n\nX = 1\n"),
    ("M1015", "X = a[0 to+]\n"),
    ("M1016", "fn a():\n    1 = b\n"),
    ("M1017", "fn match():\n    pass\n"),
    ("M1018", "X = 0 to 1 to 2\n"),
    ("M1020", "X = $'}'\n"),
];

fn codes() -> Table {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../report/codes.toml");
    fs::read_to_string(file).unwrap().parse().unwrap()
}

#[test]
fn every_example_is_a_real_message() {
    let codes = codes();
    let example = |code: &str| {
        let entry = codes
            .get(code)
            .unwrap_or_else(|| panic!("{code} is not listed"));
        assert!(!entry["meaning"].as_str().unwrap().is_empty());
        entry["example"].as_str().unwrap().to_string()
    };
    for (code, text) in MISTAKES {
        let nested = format!("X = {}1{}\n", "(".repeat(200), ")".repeat(200));
        let text = if text.is_empty() { &nested } else { text };
        let found = parse(&Source::new("a.dusa", text)).diagnostics;
        assert_eq!(found.len(), 1, "{code}");
        assert_eq!(found[0].code, code);
        assert_eq!(found[0].message, example(code), "{code}");
    }
    let broken = decode("a.dusa", vec![0xff]).unwrap_err();
    assert_eq!((broken.code, broken.message), ("M1001", example("M1001")));
    let large = decode("a.dusa", vec![b' '; MAX_BYTES + 1]).unwrap_err();
    assert_eq!((large.code, large.message), ("M1002", example("M1002")));
}

#[test]
fn no_code_of_the_front_end_is_listed_without_a_mistake() {
    let listed: BTreeSet<String> = codes()
        .keys()
        .filter(|code| code.starts_with("M1"))
        .cloned()
        .collect();
    let mut expected: BTreeSet<String> =
        MISTAKES.iter().map(|(code, _)| code.to_string()).collect();
    // The first two are about the bytes, the last is given by `medusa fmt --check`.
    expected.extend(["M1001", "M1002", "M1019"].map(String::from));
    assert_eq!(listed, expected);
}
