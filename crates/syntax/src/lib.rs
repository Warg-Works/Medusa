//! Read source and parse it into a lossless tree with diagnostics.
//! @spec FR-1, NFR-2

mod format;
mod layout;
mod lex;
mod parse;
mod tree;

use report::{Diagnostic, Severity, Source, Span};
use std::sync::Arc;

pub use format::format;
pub use tree::{Element, Node, NodeKind, Token, TokenKind, Tree};

/// Maximum accepted source size, in bytes.
pub const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_NEST: usize = 128;

/// The tree, including recovered input, and the diagnostics produced by parsing.
#[derive(Debug)]
pub struct Parsed {
    pub tree: Tree,
    pub diagnostics: Vec<Diagnostic>,
}

impl Parsed {
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == Severity::Error)
    }
}

/// Read at most one UTF-8 source file of the specified maximum size.
#[expect(
    clippy::result_large_err,
    reason = "The decoder returns a diagnostic by value as specified by the syntax interface."
)]
pub fn decode(name: &str, bytes: Vec<u8>) -> Result<Arc<Source>, Diagnostic> {
    if bytes.len() > MAX_BYTES {
        return Err(Diagnostic::error(
            "M1002",
            format!("Source file {name:?} is larger than 16 MiB"),
        ));
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Source::new(name, text)),
        Err(error) => {
            let offset = error.utf8_error().valid_up_to();
            let byte = error.as_bytes()[offset];
            let valid = std::str::from_utf8(&error.as_bytes()[..offset])
                .expect("valid_up_to ends a UTF-8 prefix");
            // Use a one-byte display stand-in at the bad byte's actual offset.
            let source = Source::new(name, format!("{valid} "));
            Err(
                Diagnostic::error("M1001", format!("Source is not UTF-8 at byte 0x{byte:02X}"))
                    .at(Span::new(&source, offset as u32..offset as u32 + 1)),
            )
        }
    }
}

/// Parse valid UTF-8, retaining the entire text even after a mistake.
pub fn parse(source: &Arc<Source>) -> Parsed {
    let (tokens, mut diagnostics) = lex::lex(source);
    let layout::Layout {
        significant,
        closes,
        diagnostics: layout_errors,
    } = layout::layout(source, &tokens);
    merge_errors(source.text(), &mut diagnostics, layout_errors);
    let (tree, errors) = parse::parse(source, tokens, significant, closes);
    merge_errors(source.text(), &mut diagnostics, errors);
    Parsed { tree, diagnostics }
}

fn merge_errors(text: &str, diagnostics: &mut Vec<Diagnostic>, mut grammar: Vec<Diagnostic>) {
    if grammar.is_empty() {
        return;
    }
    grammar.sort_by_key(|item| item.span.as_ref().map(|span| span.start));
    if diagnostics.is_empty() {
        diagnostics.extend(grammar);
        return;
    }
    // A malformed token should not cause a second grammar error on its line.
    let mut lexical = diagnostics
        .iter()
        .filter_map(|item| item.span.as_ref().map(|span| span.start as usize))
        .peekable();
    let mut grammar = grammar.into_iter().peekable();
    let mut retained = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n').chain(std::iter::once("")) {
        let end = start + line.len();
        let limit = if line.ends_with('\n') { end } else { end + 1 };
        let mut damaged = false;
        while lexical.next_if(|&offset| offset < limit).is_some() {
            damaged = true;
        }
        while let Some(error) = grammar.next_if(|item| {
            item.span
                .as_ref()
                .is_some_and(|span| (span.start as usize) < limit)
        }) {
            if !damaged {
                retained.push(error);
            }
        }
        start = end;
    }
    diagnostics.extend(retained);
    diagnostics.sort_by_key(|item| item.span.as_ref().map(|span| span.start));
}
