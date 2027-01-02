//! Diagnostics, their codes, and their text and JSON form.

use serde_json::json;
use std::fmt::Write as _;
use std::io::{self, Write};

mod source;

pub use source::{Position, Source, Span};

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

/// One diagnostic, optionally pointing at the primary and related places.
#[derive(Debug)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub cause: Option<String>,
    pub help: Vec<String>,
    pub span: Option<Span>,
    pub related: Vec<Related>,
    help_edits: Vec<(usize, Vec<Edit>)>,
}

/// A source rewrite offered as help, never applied by the reporter.
#[derive(Debug)]
pub struct Edit {
    pub span: Span,
    pub text: String,
}

/// A secondary source place and its role in the diagnostic.
#[derive(Debug)]
pub struct Related {
    pub label: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn error(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, code, message.into())
    }

    pub fn warning(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, message.into())
    }

    fn new(severity: Severity, code: &'static str, message: String) -> Self {
        Self {
            code,
            severity,
            message,
            cause: None,
            help: Vec::new(),
            span: None,
            related: Vec::new(),
            help_edits: Vec::new(),
        }
    }

    pub fn at(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    pub fn with_related(mut self, label: impl Into<String>, span: Span) -> Self {
        self.related.push(Related {
            label: label.into(),
            span,
        });
        self
    }

    pub fn with_cause(mut self, text: impl Into<String>) -> Self {
        self.cause = Some(text.into());
        self
    }

    pub fn with_help(mut self, text: impl Into<String>) -> Self {
        self.help.push(text.into());
        self
    }

    /// Add a help line and the source edits for applying it.
    pub fn with_edited_help(mut self, text: impl Into<String>, edits: Vec<Edit>) -> Self {
        self.help_edits.push((self.help.len(), edits));
        self.with_help(text)
    }

    pub fn text(&self) -> String {
        let mut text = format!(
            "{}[{}]: {}",
            self.severity.name(),
            self.code,
            self.message.trim_end_matches(['\r', '\n'])
        );
        if let Some(span) = &self.span {
            append_span(&mut text, span);
        }
        append_related(&mut text, &self.related);
        if let Some(cause) = &self.cause {
            append_detail(&mut text, "cause", cause);
        }
        for help in &self.help {
            append_detail(&mut text, "help", help);
        }
        text
    }

    pub fn json(&self) -> String {
        let mut edited = self.help_edits.iter().peekable();
        let help: Vec<_> = self
            .help
            .iter()
            .enumerate()
            .map(|(index, message)| {
                let edits: Vec<_> = if edited.peek().is_some_and(|(at, _)| *at == index) {
                    edited
                        .next()
                        .unwrap()
                        .1
                        .iter()
                        .map(|edit| json!({"span": edit.span.json(), "text": edit.text}))
                        .collect()
                } else {
                    Vec::new()
                };
                json!({"message": message, "edits": edits})
            })
            .collect();
        let related: Vec<_> = self
            .related
            .iter()
            .map(|item| json!({"label": item.label, "span": item.span.json()}))
            .collect();
        json!({
            "schema": 1, "kind": "diagnostic", "code": self.code,
            "severity": self.severity.name(), "message": self.message, "cause": self.cause,
            "span": self.span.as_ref().map(Span::json), "related": related, "help": help
        })
        .to_string()
    }
}

fn visible(text: &str) -> String {
    text.chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect()
}

fn location(source: &Source, position: Position) -> String {
    format!(
        "{}:{}:{}",
        visible(source.name()),
        position.line,
        position.column
    )
}

fn append_span(text: &mut String, span: &Span) {
    let source = &span.source;
    let start = source.position(span.start);
    let end = source.position(span.end);
    let line = source.line(start.line);
    let indent = start.column as usize - 1;
    let stop = if start.line == end.line {
        end.column as usize - 1
    } else {
        line.chars().count()
    };
    let marker = "^".repeat(stop.saturating_sub(indent).max(1));
    let padding = " ".repeat(start.line.to_string().len() + 2);
    let place = location(source, start);
    let number = start.line;
    write!(text, "\n  --> {place}\n{padding}|\n {number} |").unwrap();
    if !line.is_empty() {
        write!(text, " {}", visible(line)).unwrap();
    }
    write!(text, "\n{padding}| {:indent$}{marker}", "").unwrap();
}

fn append_related(text: &mut String, related: &[Related]) {
    let mut labels = 0;
    let mut places = 0;
    let rows: Vec<_> = related
        .iter()
        .map(|item| {
            let source = &item.span.source;
            let start = source.position(item.span.start);
            let label = visible(&item.label);
            let place = location(source, start);
            let excerpt = visible(source.line(start.line));
            labels = labels.max(label.chars().count());
            places = places.max(place.chars().count());
            (label, place, excerpt)
        })
        .collect();
    for (label, place, excerpt) in rows {
        let excerpt = excerpt.trim_start_matches(' ');
        if excerpt.is_empty() {
            write!(text, "\n  {label:labels$}  {place}").unwrap();
        } else {
            write!(text, "\n  {label:labels$}  {place:places$}  {excerpt}").unwrap();
        }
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

/// Write the counts and process status as one JSON Lines summary record.
pub fn summary_json(errors: usize, warnings: usize, exit: i32) -> String {
    json!({"schema": 1, "kind": "summary", "errors": errors, "warnings": warnings, "exit": exit})
        .to_string()
}

/// Emit diagnostics in source order, limiting errors and warnings but counting all of them.
pub fn write(
    mut diagnostics: Vec<Diagnostic>,
    json: bool,
    exit: i32,
    to: &mut impl Write,
) -> io::Result<()> {
    const LIMIT: usize = 100;
    fn key(diagnostic: &Diagnostic) -> (Option<(&str, u32)>, &str) {
        let place = diagnostic
            .span
            .as_ref()
            .map(|span| (span.source.name(), span.start));
        (place, diagnostic.code)
    }

    diagnostics.sort_by(|a, b| key(a).cmp(&key(b)));
    let (mut errors, mut warnings) = (0usize, 0usize);
    for diagnostic in diagnostics {
        let count = match diagnostic.severity {
            Severity::Error => Some(&mut errors),
            Severity::Warning => Some(&mut warnings),
            Severity::Note => None,
        };
        if let Some(count) = count {
            *count += 1;
            if *count > LIMIT {
                continue;
            }
        }
        let rendered = if json {
            diagnostic.json()
        } else {
            diagnostic.text()
        };
        writeln!(to, "{rendered}")?;
    }
    if json {
        writeln!(to, "{}", summary_json(errors, warnings, exit))?;
    } else if errors > LIMIT || warnings > LIMIT {
        let omitted = [
            (errors.saturating_sub(LIMIT), "error"),
            (warnings.saturating_sub(LIMIT), "warning"),
        ];
        let counts: Vec<_> = omitted
            .iter()
            .filter(|(count, _)| *count != 0)
            .map(|(count, noun)| {
                let plural = if *count == 1 { "" } else { "s" };
                format!("{count} more {noun}{plural}")
            })
            .collect();
        let verb = if omitted.iter().map(|(count, _)| count).sum::<usize>() == 1 {
            "is"
        } else {
            "are"
        };
        writeln!(to, "{} {verb} not shown.", counts.join(" and "))?;
    }
    Ok(())
}
