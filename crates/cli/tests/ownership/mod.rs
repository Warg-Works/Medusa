//! What the ownership tests share: the whole check, held against marked places.
#![allow(dead_code)] // each test uses its own part
use crate::semantics::{Example, FILE};
use crate::support::{Folder, medusa, text};
use report::Source;
use serde_json::{Value, json};
use std::fs;
use std::ops::Range;
use std::process::Command;

/// A program with its marks taken out: «the place» of the message and each ‹label|related place›.
/// A related place without a mark is the place of the message itself.
pub struct Marked {
    pub source: String,
    pub primary: Vec<Range<usize>>,
    pub named: Vec<(String, Range<usize>)>,
}

pub fn marked(input: &str) -> Marked {
    let mut source = String::new();
    let (mut primary, mut named) = (Vec::new(), Vec::new());
    let mut open: Vec<(usize, Option<String>)> = Vec::new();
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        match c {
            '«' => open.push((source.len(), None)),
            '‹' => {
                let label: String = chars.by_ref().take_while(|c| *c != '|').collect();
                open.push((source.len(), Some(label)));
            }
            '»' | '›' => {
                let (start, label) = open.pop().expect("an open mark");
                match label {
                    None => primary.push(start..source.len()),
                    Some(label) => named.push((label, start..source.len())),
                }
            }
            _ => source.push(c),
        }
    }
    assert!(open.is_empty(), "unclosed mark in {input}");
    Marked {
        source,
        primary,
        named,
    }
}

/// `medusa check` with everything, in one form.
fn run(folder: &Folder, json: bool, errors: usize) -> String {
    let mut command = Command::new(medusa());
    command
        .args(["check", FILE])
        .current_dir(folder.path())
        .env_remove("MEDUSA_TEST_STAGE")
        .env_remove("MEDUSA_TEST_FAULT");
    if json {
        command.arg("--json");
    }
    let output = command.output().unwrap();
    let said = text(&output.stderr).to_owned();
    assert_eq!(output.status.code(), Some(i32::from(errors != 0)), "{said}");
    assert_eq!(text(&output.stdout), "", "{said}");
    assert!(!said.contains('\u{1b}'), "{said}");
    said
}

/// Both forms of what `check` says of a program with this many errors. The file stays as it is.
pub fn report(source: &str, errors: usize) -> (String, Vec<Value>) {
    let folder = Folder::new();
    fs::write(folder.path().join(FILE), source).unwrap();
    let plain = run(&folder, false, errors);
    let lines = run(&folder, true, errors);
    let mut values: Vec<Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("no JSON: {line}")))
        .collect();
    let summary = json!({"schema":1,"kind":"summary","errors":errors,"warnings":0,"exit":i32::from(errors != 0)});
    assert_eq!(values.pop(), Some(summary), "{plain}\nin\n{source}");
    assert_eq!(values.len(), errors, "{plain}\nin\n{source}");
    assert_eq!(
        fs::read_to_string(folder.path().join(FILE)).unwrap(),
        source
    );
    assert_eq!(folder.names("."), [FILE]);
    (plain, values)
}

/// One error at the «marked» place, with these related places in this order, equal in both forms.
/// Only M3108 may carry an edit.
pub fn rejects(input: &str, code: &str, labels: &[&str]) -> Value {
    let mut program = marked(input);
    assert_eq!(program.primary.len(), 1, "one «place» in {input}");
    let primary = program.primary[0].clone();
    let (plain, mut values) = report(&program.source, 1);
    let value = values.pop().unwrap();
    let related: Vec<_> = labels
        .iter()
        .map(
            |label| match program.named.iter().position(|(name, _)| name == label) {
                Some(found) => program.named.remove(found).1,
                None => primary.clone(),
            },
        )
        .collect();
    assert!(
        program.named.is_empty(),
        "a mark without a label in {input}"
    );
    let found: Vec<_> = value["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| place["label"].as_str().unwrap())
        .collect();
    assert_eq!(found, labels, "{plain}\nin\n{}", program.source);
    let example = Example {
        source: program.source.clone(),
        primary: vec![primary],
        related: Vec::new(),
    };
    example.compare(&plain, &value, code, 0, &related);
    if code != "M3108" {
        for help in value["help"].as_array().unwrap() {
            assert_eq!(help["edits"], json!([]), "{plain}");
        }
    }
    value
}

/// The message, the cause and each line of help, word for word.
pub fn says(value: &Value, message: &str, cause: &str, helps: &[&str]) {
    assert_eq!(value["message"], message, "{value}");
    assert_eq!(value["cause"], cause, "{value}");
    assert_eq!(help(value), helps, "{value}");
}

pub fn help(value: &Value) -> Vec<String> {
    value["help"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["message"].as_str().unwrap().to_owned())
        .collect()
}

/// Message, cause and help in one text, to look for a word in.
pub fn words(value: &Value) -> String {
    let mut words = value["message"].as_str().unwrap().to_owned();
    words.push('\n');
    words.push_str(value["cause"].as_str().unwrap_or_default());
    for line in help(value) {
        words.push('\n');
        words.push_str(&line);
    }
    words
}

/// Each related place of a message, as its label and byte range.
pub fn related(value: &Value) -> Vec<(String, Range<usize>)> {
    value["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|place| {
            (
                place["label"].as_str().unwrap().to_owned(),
                span(&place["span"]),
            )
        })
        .collect()
}

pub fn span(span: &Value) -> Range<usize> {
    let offset = |end: &str| span[end]["offset"].as_u64().unwrap() as usize;
    offset("start")..offset("end")
}

/// The one error of this code at the «marked» place. Labels and words are the caller's to check.
pub fn one(input: &str, code: &str) -> Value {
    let program = marked(input);
    let (plain, mut values) = report(&program.source, 1);
    let value = values.pop().unwrap();
    assert_eq!(value["code"], code, "{plain}\nin\n{}", program.source);
    assert_eq!(
        span(&value["span"]),
        program.primary[0],
        "{plain}\nin\n{}",
        program.source
    );
    let head = format!("error[{code}]: {}\n", value["message"].as_str().unwrap());
    assert!(plain.starts_with(&head), "{plain}");
    value
}

/// Code, line and marked text of each message, and the lines of the functions left out.
pub fn answer(source: &str) -> (Vec<(&'static str, usize, String)>, Vec<usize>) {
    let file = Source::new(FILE, source);
    let parsed = syntax::parse(&file);
    assert!(
        parsed.diagnostics.is_empty(),
        "invalid fixture: {source}\n{:?}",
        parsed.diagnostics.first().map(|d| (d.code, &d.message))
    );
    let checked = check::check(&file, &parsed);
    let line = |offset: u32| source[..offset as usize].matches('\n').count() + 1;
    let messages = checked
        .diagnostics
        .iter()
        .map(|d| {
            let place = d.span.as_ref().expect("a place in the file");
            let words = &source[place.start as usize..place.end as usize];
            (d.code, line(place.start), words.to_owned())
        })
        .collect();
    let left = checked
        .left_out()
        .iter()
        .map(|place| line(place.range.start))
        .collect();
    (messages, left)
}

/// No message, and every function was checked.
pub fn passes(source: &str) {
    let (messages, left) = answer(source);
    assert!(messages.is_empty(), "{messages:?} in\n{source}");
    assert!(left.is_empty(), "left out at lines {left:?} in\n{source}");
}

/// These messages, by code, line and marked text, and every function checked.
pub fn messages(source: &str, expected: &[(&str, usize, &str)]) {
    let (mut found, left) = answer(source);
    assert!(left.is_empty(), "left out at lines {left:?} in\n{source}");
    found.sort_by_key(|(_, line, _)| *line);
    let found: Vec<_> = found
        .iter()
        .map(|(code, line, words)| (*code, *line, words.as_str()))
        .collect();
    assert_eq!(found, expected, "{source}");
}
