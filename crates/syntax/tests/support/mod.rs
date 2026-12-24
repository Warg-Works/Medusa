//! What the tests of the crate syntax share: outlines, messages with places, and samples.
#![allow(dead_code)] // each test uses its own part

use report::{Severity, Source};
use std::fs;
use std::path::Path;
use syntax::{Parsed, parse};

pub fn parsed(text: &str) -> Parsed {
    parse(&Source::new("a.dusa", text))
}

/// The outline of a file without any message.
pub fn outline(text: &str) -> String {
    assert_eq!(problems(text), [""; 0], "in\n{text}");
    let outline = format!("{:?}", parsed(text).tree);
    inside(&outline, "(File ", ")").to_string()
}

/// The outline of one statement in a function.
pub fn statement(text: &str) -> String {
    let outline = outline(&in_function(text));
    inside(
        &outline,
        "(Function fn sample (Parameters ( )) (Suite : ",
        "))",
    )
    .to_string()
}

/// The outline of one expression. It is the value of a constant, so its lines keep their indentation.
pub fn expression(text: &str) -> String {
    let outline = outline(&format!("X = {text}\n"));
    inside(&outline, "(Constant X = ", ")").to_string()
}

fn inside<'a>(outline: &'a str, before: &str, after: &str) -> &'a str {
    outline
        .strip_prefix(before)
        .and_then(|rest| rest.strip_suffix(after))
        .unwrap_or_else(|| panic!("{outline} is not {before}...{after}"))
}

pub fn in_function(text: &str) -> String {
    let mut out = String::from("fn sample():\n");
    for line in text.lines() {
        if !line.is_empty() {
            out += "    ";
        }
        out += line;
        out.push('\n');
    }
    out
}

/// Each message as `code line:column-line:column`, in the order of the file.
/// Related places follow as `; label line:column`.
pub fn problems(text: &str) -> Vec<String> {
    let mut found: Vec<_> = parsed(text)
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let span = diagnostic.span.as_ref().expect("a place in the file");
            assert_eq!(span.source.name(), "a.dusa");
            let [start, end] = [span.start, span.end].map(|offset| span.source.position(offset));
            let mut line = format!(
                "{} {}:{}-{}:{}",
                diagnostic.code, start.line, start.column, end.line, end.column
            );
            for related in &diagnostic.related {
                let place = related.span.source.position(related.span.start);
                line += &format!("; {} {}:{}", related.label, place.line, place.column);
            }
            (span.start, span.end, line)
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, _, line)| line).collect()
}

/// The same for lines in a function. The first of them is line 2, and column 1
/// of them is column 5.
pub fn problems_inside(text: &str) -> Vec<String> {
    problems(&in_function(text))
}

/// The message of the only error.
pub fn message(text: &str) -> String {
    let parsed = parsed(text);
    let [diagnostic] = &parsed.diagnostics[..] else {
        panic!("{} messages for {text:?}", parsed.diagnostics.len());
    };
    assert!(matches!(diagnostic.severity, Severity::Error));
    diagnostic.message.clone()
}

/// Every sample of Medusa in the specification, as a file with its name.
pub fn samples() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut samples = vec![(
        "thin.dusa".to_string(),
        fs::read_to_string(root.join("crates/plan/src/thin.dusa")).unwrap(),
    )];
    let mut files: Vec<_> = fs::read_dir(root.join("docs/specification"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|end| end == "md"))
        .collect();
    files.sort();
    for file in files {
        let text = fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
        for (number, block) in text.split("\n```medusa\n").skip(1).enumerate() {
            let block = block.split("\n```").next().unwrap();
            let name = format!("{}#{number}", file.file_stem().unwrap().to_str().unwrap());
            samples.push((name, as_file(block)));
        }
    }
    samples
}

/// Some samples are only lines of a function. Imports before them stay outside.
fn as_file(block: &str) -> String {
    let lines: Vec<&str> = block.lines().collect();
    let begins = |line: &str, words: &[&str]| words.iter().any(|word| line.starts_with(word));
    let imports = lines
        .iter()
        .take_while(|line| line.is_empty() || begins(line, &["import ", "from "]))
        .count();
    let declarations = [
        "public ",
        "@",
        "fn ",
        "async fn ",
        "record ",
        "component ",
        "trait ",
        "enum ",
        "type ",
        "alias ",
        "extern ",
        "impl",
    ];
    let mut out: String = lines[..imports]
        .iter()
        .map(|line| format!("{line}\n"))
        .collect();
    let rest = lines[imports..].join("\n") + "\n";
    match lines.get(imports) {
        Some(line) if !begins(line, &declarations) => out += &in_function(&rest),
        Some(_) => out += &rest,
        None => {}
    }
    out
}

/// Tokens in any order, 20,000 short files that are the same each time.
pub fn random_texts() -> impl Iterator<Item = String> {
    let words = [
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        ":",
        ",",
        "=",
        "=>",
        "->",
        ".",
        "?",
        "??",
        "*",
        "-",
        "@",
        "|",
        "\n",
        "\n    ",
        "\n        ",
        "\n\t",
        " ",
        "a",
        "1",
        "'b'",
        "$'{",
        "}'",
        "$[ a ]$",
        "#[",
        "]#",
        "fn ",
        "if ",
        "else",
        "for ",
        "in ",
        "to",
        "to+",
        "step ",
        "match ",
        "case ",
        "record ",
        "component ",
        "where ",
        "return ",
        "launch ",
        "shared",
        "borrow ",
        "enum ",
        "type ",
        "impl ",
        "loop",
        "not ",
        "write ",
        "public",
        "import ",
        "from ",
        "parallel ",
        "async ",
        ";",
        "\\",
        "é",
    ];
    // A fixed row of numbers, so that a failure comes again.
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    (0..20_000).map(move |_| {
        (0..2 + next() % 30)
            .map(|_| words[next() % words.len()])
            .collect()
    })
}
