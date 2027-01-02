//! Run the checker on marked examples and compare the two diagnostic formats.
#![allow(dead_code)]
use crate::support::{Folder, medusa, text};
use serde_json::{Value, json};
use std::{fs, ops::Range, process::Command};

pub const FILE: &str = "main.dusa";

pub fn save(folder: &Folder, source: &str) {
    fs::write(folder.path().join(FILE), source).unwrap();
}

pub fn source_in(folder: &Folder) -> String {
    fs::read_to_string(folder.path().join(FILE)).unwrap()
}

/// The source without markers, with byte ranges of «primary» and ‹related› tokens.
pub struct Example {
    pub source: String,
    pub primary: Vec<Range<usize>>,
    pub related: Vec<Range<usize>>,
}

impl Example {
    pub fn new(marked: &str) -> Self {
        let mut source = String::new();
        let mut primary = Vec::new();
        let mut related = Vec::new();
        let mut open = None;
        for c in marked.chars() {
            match c {
                '«' | '‹' => assert!(open.replace((c, source.len())).is_none()),
                '»' | '›' => {
                    let (start, offset) = open.take().unwrap();
                    match (start, c) {
                        ('«', '»') => primary.push(offset..source.len()),
                        ('‹', '›') => related.push(offset..source.len()),
                        _ => panic!("mismatched marks in {marked}"),
                    }
                }
                _ => source.push(c),
            }
        }
        assert!(open.is_none(), "{marked}");
        Self {
            source,
            primary,
            related,
        }
    }

    fn position(&self, offset: usize) -> Value {
        let before = &self.source[..offset];
        let line = before.matches('\n').count() + 1;
        let column = before.rsplit('\n').next().unwrap().chars().count() + 1;
        json!({"line":line,"column":column,"offset":offset})
    }

    pub fn span(&self, range: &Range<usize>) -> Value {
        json!({"file":FILE,"start":self.position(range.start),"end":self.position(range.end)})
    }

    pub fn compare(
        &self,
        plain: &str,
        value: &Value,
        code: &str,
        index: usize,
        related: &[Range<usize>],
    ) {
        let span = self.span(&self.primary[index]);
        assert_eq!(value["schema"], 1);
        assert_eq!(value["kind"], "diagnostic");
        assert_eq!(value["code"], code, "{plain}");
        assert_eq!(value["span"], span, "{plain}");
        let message = value["message"].as_str().unwrap();
        let severity = value["severity"].as_str().unwrap();
        assert!(!message.is_empty());
        let header = format!(
            "{severity}[{code}]: {message}\n  --> {FILE}:{}:{}\n",
            span["start"]["line"], span["start"]["column"]
        );
        assert!(plain.contains(&header), "{header} missing in {plain}");
        let found = value["related"].as_array().unwrap();
        assert_eq!(found.len(), related.len(), "{plain}");
        for (place, range) in found.iter().zip(related) {
            let expected = self.span(range);
            assert_eq!(place["span"], expected, "{plain}");
            let label = place["label"].as_str().unwrap();
            let location = format!(
                "{FILE}:{}:{} ",
                expected["start"]["line"], expected["start"]["column"]
            );
            assert!(
                !label.is_empty()
                    && plain.lines().any(
                        |line| line.trim_start().starts_with(label) && line.contains(&location)
                    ),
                "{plain}"
            );
        }
        if let Some(cause) = value["cause"].as_str() {
            assert!(plain.contains(&format!("cause: {cause}")), "{plain}");
        }
        for item in value["help"].as_array().unwrap() {
            assert!(
                plain.contains(&format!("help: {}", item["message"].as_str().unwrap())),
                "{plain}"
            );
        }
    }
}

/// Run a read-only command twice. The counts include any suppressed diagnostics.
pub fn observe(
    folder: &Folder,
    args: &[&str],
    errors: usize,
    warnings: usize,
) -> (String, Vec<Value>) {
    let source = source_in(folder);
    let exit = i32::from(errors != 0);
    let invoke = |args: &[&str]| {
        // These tests are about names and types: ownership has tests of its own.
        let out = Command::new(medusa())
            .args(args)
            .current_dir(folder.path())
            .env("MEDUSA_TEST_STAGE", "types")
            .env_remove("MEDUSA_TEST_FAULT")
            .output()
            .unwrap();
        let stderr = text(&out.stderr);
        assert_eq!(
            out.status.code(),
            Some(exit),
            "{args:?} on\n{source}\n{stderr}"
        );
        assert!(out.stdout.is_empty());
        assert!(!stderr.contains('\x1b'));
        assert_eq!(source_in(folder), source);
        assert_eq!(folder.names("."), [FILE]);
        stderr.to_owned()
    };
    let plain = invoke(args);
    let mut args = args.to_vec();
    args.push("--json");
    let json = invoke(&args);
    let mut values: Vec<Value> = json
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(
        values.pop().unwrap(),
        json!({"schema":1,"kind":"summary","errors":errors,"warnings":warnings,"exit":exit}),
        "{plain}"
    );
    for (severity, count) in [("error", errors), ("warning", warnings)] {
        assert_eq!(
            values.iter().filter(|v| v["severity"] == severity).count(),
            count.min(100),
            "{plain}"
        );
        assert_eq!(
            plain
                .lines()
                .filter(|line| line.starts_with(&format!("{severity}[")))
                .count(),
            count.min(100),
            "{plain}"
        );
    }
    assert_eq!(values.len(), errors.min(100) + warnings.min(100));
    if values.is_empty() {
        assert_eq!(plain, "");
    }
    (plain, values)
}

pub fn accepts(source: &str) {
    let folder = Folder::new();
    save(&folder, source);
    observe(&folder, &["check", FILE], 0, 0);
}

pub fn rejects(marked: &str, code: &str, words: &[&str]) -> Value {
    let example = Example::new(marked);
    let folder = Folder::new();
    save(&folder, &example.source);
    single(&folder, &["check", FILE], &example, code, words)
}

pub fn single(
    folder: &Folder,
    args: &[&str],
    example: &Example,
    code: &str,
    words: &[&str],
) -> Value {
    assert_eq!(example.primary.len(), 1);
    assert_eq!(source_in(folder), example.source);
    let (plain, mut values) = observe(folder, args, 1, 0);
    let value = values.pop().unwrap();
    example.compare(&plain, &value, code, 0, &example.related);
    let mut facts = value["message"].as_str().unwrap().to_owned();
    facts.push_str(&format!(
        "\n{}",
        value["cause"].as_str().unwrap_or_default()
    ));
    for item in value["help"].as_array().unwrap() {
        facts.push_str(&format!("\n{}", item["message"].as_str().unwrap()));
    }
    for word in words {
        assert!(facts.contains(word), "{word} missing from {facts}");
    }
    value
}

pub fn body(lines: &str) -> String {
    let mut source = String::from("fn main():\n");
    for line in lines.lines() {
        source.push_str(&format!("    {line}\n"));
    }
    source
}
