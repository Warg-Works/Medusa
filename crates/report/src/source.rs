//! Source text and byte ranges with one-based line and scalar columns.

use serde_json::{Value, json};
use std::{ops::Range, sync::Arc};

/// A file as supplied by the caller, with its physical line starts indexed.
#[derive(Debug)]
pub struct Source {
    name: String,
    text: String,
    lines: Vec<usize>,
}

/// A one-based line number and Unicode scalar column.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    pub line: u32,
    pub column: u32,
}

/// A half-open byte range in one file.
#[derive(Clone, Debug)]
pub struct Span {
    pub source: Arc<Source>,
    pub start: u32,
    pub end: u32,
}

impl Source {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Arc<Self> {
        let text = text.into();
        let lines = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(offset, _)| offset + 1))
            .collect();
        Arc::new(Self {
            name: name.into(),
            text,
            lines,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Report an interior byte at its scalar, or an offset past the file at EOF.
    pub fn position(&self, offset: u32) -> Position {
        let offset = (offset as usize).min(self.text.len());
        let line = self.lines.partition_point(|&start| start <= offset);
        let range = self.line_range(line);
        let end = self.text.floor_char_boundary(offset.min(range.end));
        Position {
            line: line as u32,
            column: 1 + self.text[range.start..end].chars().count() as u32,
        }
    }

    pub(crate) fn line(&self, line: u32) -> &str {
        &self.text[self.line_range(line as usize)]
    }

    fn line_range(&self, line: usize) -> Range<usize> {
        let start = self.lines[line - 1];
        let end = match self.lines.get(line) {
            Some(&next) if self.text[start..next].ends_with("\r\n") => next - 2,
            Some(&next) => next - 1,
            None => self.text.len(),
        };
        start..end
    }
}

impl Span {
    pub fn new(source: &Arc<Source>, range: Range<u32>) -> Self {
        Self {
            source: Arc::clone(source),
            start: range.start,
            end: range.end,
        }
    }

    pub(crate) fn json(&self) -> Value {
        let at = |offset| {
            let Position { line, column } = self.source.position(offset);
            json!({"line": line, "column": column, "offset": offset})
        };
        json!({"file": self.source.name(), "start": at(self.start), "end": at(self.end)})
    }
}
