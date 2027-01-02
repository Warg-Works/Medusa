//! Run every case of a test and check messages whose place is only roughly fixed.
#![allow(dead_code)] // each test uses its own part
use crate::semantics::{Example, FILE, observe, save};
use crate::support::Folder;
use report::Source;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::Display;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The cases of one test. All run, and the end names each that failed.
#[derive(Default)]
pub struct Cases {
    failed: Vec<String>,
}

impl Cases {
    pub fn case(&mut self, name: impl Display, run: impl FnOnce()) {
        if let Err(error) = catch_unwind(AssertUnwindSafe(run)) {
            let said = error
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| error.downcast_ref::<&str>().copied())
                .unwrap_or("a panic without words");
            let short: String = said.chars().take(400).collect();
            self.failed.push(format!(
                "{name:.200}\n    {}",
                short.replace('\n', "\n    ")
            ));
        }
    }

    pub fn finish(self) {
        assert!(
            self.failed.is_empty(),
            "{} cases failed:\n{}",
            self.failed.len(),
            self.failed.join("\n")
        );
    }
}

/// What the stage of names and types says of a program without a syntax error.
pub struct Answer {
    /// Code, place and words of each message, in source order.
    pub messages: Vec<(&'static str, Range<usize>, String)>,
    /// The places that are left to a later module.
    pub undecided: Vec<(Range<usize>, &'static str)>,
}

pub fn answer(text: &str) -> Answer {
    let source = Source::new(FILE, text);
    let parsed = syntax::parse(&source);
    assert!(
        parsed.diagnostics.is_empty(),
        "invalid fixture: {text}\n{:?}",
        parsed.diagnostics.first().map(|d| (d.code, &d.message))
    );
    let checked = check::types(&source, &parsed);
    let mut messages: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| {
            let span = d.span.as_ref().expect("a place in the file");
            (
                d.code,
                span.start as usize..span.end as usize,
                d.message.clone(),
            )
        })
        .collect();
    messages.sort_by_key(|(code, range, _)| (range.start, range.end, *code));
    // M9002 says that `check` has a gap. No test that reads its answer accepts one.
    assert!(
        messages.iter().all(|(code, ..)| *code != "M9002"),
        "a gap in the checker: {messages:?} in\n{text}"
    );
    let mut undecided: Vec<_> = checked
        .undecided()
        .iter()
        .map(|place| {
            (
                place.range.start as usize..place.range.end as usize,
                place.module,
            )
        })
        .collect();
    undecided.sort_by_key(|(range, module)| (range.start, range.end, *module));
    Answer {
        messages,
        undecided,
    }
}

impl Answer {
    pub fn codes(&self) -> Vec<&'static str> {
        self.messages.iter().map(|(code, ..)| *code).collect()
    }

    pub fn modules(&self) -> BTreeSet<&'static str> {
        self.undecided.iter().map(|(_, module)| *module).collect()
    }
}

/// The line and column of an offset, to hold two forms of one program against each other.
pub fn at_line(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap().chars().count() + 1;
    (line, column)
}

/// No message, and each listed place has a module that a later pass knows.
pub fn left_to(source: &str, module: &str) {
    let found = answer(source);
    assert!(
        found.messages.is_empty(),
        "{:?} in\n{source}",
        found.messages
    );
    assert!(
        found.modules().contains(module) && !found.modules().contains("none"),
        "not left to {module}: {:?} in\n{source}",
        found.undecided
    );
}

/// One message with one of these codes, whose place lies in the «mark», equal in text and JSON.
/// With several marks the place may lie in any of them.
pub fn within(marked: &str, codes: &[&str]) -> Value {
    let mut example = Example::new(marked);
    let folder = Folder::new();
    save(&folder, &example.source);
    let (plain, mut values) = observe(&folder, &["check", FILE], 1, 0);
    let value = values.pop().unwrap();
    let code = value["code"].as_str().unwrap();
    assert!(
        codes.contains(&code),
        "{code} is none of {codes:?}: {plain}"
    );
    let offset = |place: &Value, end: &str| place["span"][end]["offset"].as_u64().unwrap() as usize;
    let place = offset(&value, "start")..offset(&value, "end");
    assert!(
        example
            .primary
            .iter()
            .any(|mark| mark.start <= place.start && place.end <= mark.end),
        "the place {:?} is outside the marks: {plain}",
        &example.source[place.clone()]
    );
    let related: Vec<_> = value["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|other| offset(other, "start")..offset(other, "end"))
        .collect();
    example.primary = vec![place];
    example.compare(&plain, &value, code, 0, &related);
    value
}

/// Message, cause and help of a diagnostic in one text.
pub fn words(value: &Value) -> String {
    let mut words = value["message"].as_str().unwrap().to_owned();
    words.push('\n');
    words.push_str(value["cause"].as_str().unwrap_or_default());
    for item in value["help"].as_array().unwrap() {
        words.push('\n');
        words.push_str(item["message"].as_str().unwrap());
    }
    words
}

/// The help lines of a diagnostic.
pub fn help(value: &Value) -> Vec<String> {
    value["help"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["message"].as_str().unwrap().to_owned())
        .collect()
}

/// The lines of a function with these parameters, indented.
pub fn function(params: &str, lines: &str) -> String {
    let mut source = format!("fn f({params}):\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}
