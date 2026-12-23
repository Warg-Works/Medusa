//! Diagnostics, their codes, and their text and JSON form.

use serde_json::json;

/// A diagnostic's severity, shared by text and JSON output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl Severity {
    fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
        }
    }
}

/// One diagnostic without a source span.
#[derive(Debug)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub cause: Option<String>,
    pub help: Vec<String>,
}

impl Diagnostic {
    pub fn error(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            cause: None,
            help: Vec::new(),
        }
    }

    pub fn with_cause(mut self, text: impl Into<String>) -> Self {
        self.cause = Some(text.into());
        self
    }

    pub fn with_help(mut self, text: impl Into<String>) -> Self {
        self.help.push(text.into());
        self
    }

    pub fn text(&self) -> String {
        let mut text = format!(
            "{}[{}]: {}",
            self.severity.name(),
            self.code,
            self.message.trim_end_matches(['\r', '\n'])
        );
        if let Some(cause) = &self.cause {
            append_detail(&mut text, "cause", cause);
        }
        for help in &self.help {
            append_detail(&mut text, "help", help);
        }
        text
    }

    pub fn json(&self) -> String {
        let help: Vec<_> = self
            .help
            .iter()
            .map(|message| json!({"message": message, "edits": []}))
            .collect();
        json!({
            "schema": 1, "kind": "diagnostic", "code": self.code,
            "severity": self.severity.name(), "message": self.message, "cause": self.cause,
            "span": null, "related": [], "help": help
        })
        .to_string()
    }
}

fn append_detail(text: &mut String, label: &str, detail: &str) {
    let mut lines = detail.trim_end_matches(['\r', '\n']).lines();
    text.push_str("\n  ");
    text.push_str(label);
    text.push(':');
    if let Some(line) = lines.next() {
        text.push(' ');
        text.push_str(line);
    }
    for line in lines {
        text.push_str("\n    ");
        text.push_str(line);
    }
}

pub fn summary_json(errors: usize, warnings: usize, exit: i32) -> String {
    json!({"schema": 1, "kind": "summary", "errors": errors, "warnings": warnings, "exit": exit})
        .to_string()
}
