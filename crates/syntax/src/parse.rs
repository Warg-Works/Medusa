//! Recognize syntax over the raw tokens, leaving trivia and erroneous bytes in the tree.

use crate::MAX_NEST;
use crate::layout::Significant;
use crate::tree::{Builder, NodeKind, RawToken, TokenKind, Tree};
use report::{Diagnostic, Source, Span};
use std::{ops::Range, sync::Arc};

mod declaration;
mod expression;
mod pattern;
mod statement;

/// The grammar selected by the header of the surrounding suite.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Lines {
    File,
    Body,
    Members,
    Enum,
    Predicates,
    Arms { values: bool },
}

/// A parser position at which a node may gather the subtrees produced since it.
#[derive(Clone, Copy)]
struct Mark {
    roots: usize,
    start: usize,
}

/// A cursor over significant tokens and the syntax nodes and errors found so far.
struct Parser<'a> {
    source: &'a Arc<Source>,
    raw: Vec<RawToken>,
    significant: Vec<Significant>,
    closes: Vec<usize>,
    cursor: usize,
    consumed: usize,
    join_until: usize,
    dedent_at: Option<usize>,
    depth: usize,
    failed: bool,
    diagnostics: Vec<Diagnostic>,
    builder: Builder,
}

pub(crate) fn parse(
    source: &Arc<Source>,
    raw: Vec<RawToken>,
    significant: Vec<Significant>,
    closes: Vec<usize>,
) -> (Tree, Vec<Diagnostic>) {
    let mut parser = Parser {
        source,
        raw,
        significant,
        closes,
        cursor: 0,
        consumed: 0,
        join_until: 0,
        dedent_at: None,
        depth: 0,
        failed: false,
        diagnostics: Vec::new(),
        builder: Builder::default(),
    };
    parser.lines(Lines::File, 0);
    parser
        .builder
        .finish(0, NodeKind::File, 0..parser.raw.len());
    (parser.builder.tree(source, parser.raw), parser.diagnostics)
}

impl Parser<'_> {
    fn lines(&mut self, context: Lines, indent: u32) -> bool {
        self.skip_lines();
        let mut unexpected = false;
        let mut has_statement = false;
        while self.kind().is_some() {
            let actual = self.indent(indent);
            if actual < indent {
                self.dedent_at = Some(self.cursor);
                break;
            }
            if actual > indent && !unexpected {
                let message = if self.dedent_at == Some(self.cursor) {
                    "No open block has this indentation"
                } else {
                    "Unexpected indentation without a block header"
                };
                self.indent_error(message);
            }
            unexpected = actual > indent;
            has_statement |= self.line(context, indent);
            self.skip_lines();
        }
        has_statement
    }

    fn line(&mut self, context: Lines, indent: u32) -> bool {
        self.failed = false;
        let mark = self.mark();
        let line_indent = self.indent(indent);
        if self.kind() == Some(TokenKind::Doc) {
            if matches!(context, Lines::Body | Lines::Arms { .. }) {
                self.expected("a statement");
                self.bump();
                self.end_line();
                self.finish(mark, NodeKind::Error);
                return true;
            }
            if !self.document(indent) {
                return false;
            }
        }
        let kind = match context {
            Lines::Body => self.statement(mark, indent),
            Lines::Arms { values } => self.arm(indent, values),
            Lines::Enum => self.variant(),
            Lines::Predicates => {
                self.predicate(indent);
                self.end_line();
                NodeKind::Predicate
            }
            Lines::File | Lines::Members => self.declaration(context, indent),
        };
        if self.failed && self.eol() {
            self.discard_block(line_indent);
        }
        // A line with no matching indentation is not a module declaration.
        let kind = if matches!(context, Lines::File) && line_indent > indent {
            NodeKind::Error
        } else {
            kind
        };
        self.finish(mark, kind);
        true
    }

    fn document(&mut self, indent: u32) -> bool {
        let span = Span::new(self.source, self.token(0).unwrap().range());
        self.bump();
        let mut detached = false;
        while self.kind() == Some(TokenKind::Newline) {
            detached |= self.significant[self.cursor].blank;
            self.bump();
        }
        let attached = !detached
            && !matches!(self.kind(), None | Some(TokenKind::Doc))
            && self.indent(indent) == indent;
        if !attached {
            self.diagnostics.push(
                Diagnostic::warning("M1014", "Documentation belongs to no declaration").at(span),
            );
        }
        attached
    }

    fn header_end(&mut self, context: Lines, indent: u32) {
        if self.text() == ":" {
            self.suite(context, indent);
        } else {
            let mark = self.mark();
            self.expected("':'");
            self.end_line();
            if self.block_lines(context, indent, None) {
                self.finish(mark, NodeKind::Suite);
            }
        }
    }

    fn suite(&mut self, context: Lines, parent: u32) {
        let mark = self.mark();
        let colon = self.token(0).unwrap().range();
        self.bump();
        if !self.eol() {
            self.expected("an end of line");
            self.end_line();
            self.finish(mark, NodeKind::Suite);
            return;
        }
        self.block_lines(context, parent, Some(colon));
        self.finish(mark, NodeKind::Suite);
    }

    fn block_lines(&mut self, context: Lines, parent: u32, colon: Option<Range<u32>>) -> bool {
        self.skip_lines();
        let expected = parent + 4;
        if self.kind().is_none() || self.indent(expected) <= parent {
            self.empty_block(colon);
            return false;
        }
        if !self.enter(MAX_NEST) {
            return self.discard_block(parent);
        }
        let indent = self.indent(expected);
        if indent != expected && !self.failed {
            self.indent_error("A block must be indented by 4 spaces");
        }
        if !self.lines(context, indent) {
            self.empty_block(colon);
        }
        self.depth -= 1;
        true
    }

    fn empty_block(&mut self, colon: Option<Range<u32>>) {
        if !self.failed
            && let Some(colon) = colon
        {
            self.diagnostics.push(
                Diagnostic::error("M1006", "A block needs at least one statement")
                    .at(Span::new(self.source, colon))
                    .with_help("Write 'pass' for an empty operation."),
            );
        }
    }

    fn discard_block(&mut self, parent: u32) -> bool {
        // Leave the first sibling (or dedent) to the suite that called us.
        self.skip_lines();
        if self.kind().is_none() || self.indent(parent) <= parent {
            return false;
        }
        let mark = self.mark();
        while self.kind().is_some() && self.indent(parent) > parent {
            while !self.eol() {
                self.bump();
            }
            self.skip_lines();
        }
        self.finish(mark, NodeKind::Error);
        true
    }

    fn interpolated(&mut self) {
        let mark = self.mark();
        self.bump();
        loop {
            match self.kind() {
                Some(TokenKind::StringText) => self.bump(),
                Some(TokenKind::FieldOpen) => self.placeholder(),
                Some(TokenKind::StringClose) => {
                    self.bump();
                    break;
                }
                _ => {
                    self.expected("the end of the string");
                    break;
                }
            }
        }
        self.finish(mark, NodeKind::Interpolated);
    }

    fn placeholder(&mut self) {
        let mark = self.mark();
        let outer = self.join_until;
        let close = self.closes[self.cursor];
        debug_assert!(close > self.cursor, "the lexer emits only complete fields");
        self.join_until = outer.max(close);
        self.bump();
        if !self.failed {
            self.expression(0);
        }
        if self.kind() == Some(TokenKind::FieldFormat) {
            self.bump();
        }
        if self.cursor < close {
            let tail = self.mark();
            self.expected("the end of the field");
            while self.cursor < close {
                self.bump();
            }
            self.finish(tail, NodeKind::Error);
        }
        self.join_until = outer;
        if self.cursor == close {
            self.bump();
        }
        self.finish(mark, NodeKind::Placeholder);
    }

    fn enter_form(&mut self) -> bool {
        // The outer call reads a form but does not itself nest it.
        self.enter(MAX_NEST + 1)
    }

    fn enter(&mut self, limit: usize) -> bool {
        if self.depth >= limit {
            self.too_deep()
        } else {
            self.depth += 1;
            true
        }
    }

    fn can_nest_form(&mut self) -> bool {
        self.depth <= MAX_NEST || self.too_deep()
    }

    fn too_deep(&mut self) -> bool {
        self.error(
            "M1013",
            "Syntax nests more than 128 levels deep".to_string(),
        );
        false
    }

    fn mark(&self) -> Mark {
        Mark {
            roots: self.builder.mark(),
            start: self
                .significant
                .get(self.cursor)
                .map_or(self.raw.len(), |token| token.raw),
        }
    }

    fn finish(&mut self, mark: Mark, kind: NodeKind) {
        self.builder
            .finish(mark.roots, kind, mark.start..self.consumed.max(mark.start));
    }

    fn token(&self, n: usize) -> Option<&RawToken> {
        self.token_at((0..n).fold(self.cursor, |index, _| self.after(index)))
    }

    fn token_at(&self, index: usize) -> Option<&RawToken> {
        self.significant
            .get(index)
            .map(|token| &self.raw[token.raw])
    }

    fn after(&self, index: usize) -> usize {
        let mut next = index + 1;
        while next < self.join_until
            && self.token_at(next).is_some_and(|token| {
                token.kind == TokenKind::Newline && token.text(self.source.text()) != ";"
            })
        {
            next += 1;
        }
        next
    }

    fn kind(&self) -> Option<TokenKind> {
        self.token(0).map(|token| token.kind)
    }

    fn text(&self) -> &str {
        self.peek(0)
    }

    fn peek(&self, n: usize) -> &str {
        self.token(n)
            .map_or("", |token| token.text(self.source.text()))
    }

    fn bump(&mut self) {
        if let Some(token) = self.significant.get(self.cursor) {
            self.consumed = token.raw + 1;
            self.cursor = self.after(self.cursor);
        }
    }

    fn eat(&mut self, text: &str) -> bool {
        if self.text() == text {
            self.bump();
            true
        } else {
            false
        }
    }

    fn require(&mut self, text: &str) -> bool {
        if self.eat(text) {
            true
        } else {
            self.expected(&format!("{text:?}"));
            false
        }
    }

    fn name(&mut self) {
        self.checked_name(false);
    }

    fn checked_name(&mut self, allow_to: bool) {
        if self.kind() == Some(TokenKind::Word) {
            let word = self.text();
            if (!allow_to || word != "to") && reserved(word) {
                self.error(
                    "M1017",
                    format!("Reserved word {word:?} cannot be used as a name"),
                );
            }
            self.bump();
        } else {
            self.expected("a name");
        }
    }

    fn indent(&self, expected: u32) -> u32 {
        let line = &self.significant[self.cursor];
        if line.tabbed {
            expected
        } else {
            line.indent.end - line.indent.start
        }
    }

    fn indent_error(&mut self, message: &str) {
        let range = self.significant[self.cursor].indent.clone();
        self.diagnostics
            .push(Diagnostic::error("M1005", message).at(Span::new(self.source, range)));
    }

    fn eol(&self) -> bool {
        self.eol_at(self.cursor)
    }

    fn eol_at(&self, index: usize) -> bool {
        self.token_at(index)
            .is_none_or(|token| token.kind == TokenKind::Newline)
    }

    // A continuation keyword only belongs to this header at the same indentation.
    fn continue_line(&mut self, indent: u32, words: &[&str]) -> bool {
        if self.kind() != Some(TokenKind::Newline) || self.text() == ";" {
            return false;
        }
        let mut at = self.cursor + 1;
        while let Some(token) = self.token_at(at) {
            if token.kind != TokenKind::Newline || token.text(self.source.text()) == ";" {
                let line = &self.significant[at];
                if words.contains(&token.text(self.source.text()))
                    && (line.tabbed || line.indent.end - line.indent.start == indent)
                {
                    while self.cursor < at {
                        self.bump();
                    }
                    return true;
                }
                break;
            }
            at += 1;
        }
        false
    }

    fn end_line(&mut self) {
        if !self.eol() {
            let mark = self.mark();
            self.expected("an end of line");
            while !self.eol() {
                self.bump();
            }
            self.finish(mark, NodeKind::Error);
        }
    }

    fn skip_lines(&mut self) {
        while self.kind() == Some(TokenKind::Newline) {
            self.bump();
        }
    }

    fn expected(&mut self, expected: &str) {
        let found = if self.eol() {
            "end of the line".to_string()
        } else {
            format!("{:?}", self.text())
        };
        self.error("M1012", format!("Expected {expected}, found {found}"));
    }

    fn error(&mut self, code: &'static str, message: String) {
        let range = match self.token(0) {
            Some(token) if token.kind != TokenKind::Newline => token.range(),
            other => {
                let offset = if self.consumed == 0 {
                    other.map_or(0, |token| token.start)
                } else {
                    self.raw[self.consumed - 1].end
                };
                offset..offset
            }
        };
        self.error_at(code, message, range);
    }

    fn error_at(&mut self, code: &'static str, message: String, range: Range<u32>) {
        if !self.failed {
            self.failed = true;
            self.diagnostics
                .push(Diagnostic::error(code, message).at(Span::new(self.source, range)));
        }
    }
}

fn reserved(word: &str) -> bool {
    matches!(
        word,
        "alias"
            | "and"
            | "as"
            | "async"
            | "await"
            | "borrow"
            | "break"
            | "case"
            | "component"
            | "comptime"
            | "continue"
            | "defer"
            | "delegate"
            | "discard"
            | "dyn"
            | "elif"
            | "else"
            | "enum"
            | "fn"
            | "for"
            | "from"
            | "if"
            | "implements"
            | "import"
            | "in"
            | "inherit"
            | "is"
            | "launch"
            | "loop"
            | "match"
            | "move"
            | "not"
            | "or"
            | "parallel"
            | "pass"
            | "record"
            | "requires"
            | "return"
            | "shared"
            | "spawn"
            | "task_group"
            | "to"
            | "trait"
            | "unsafe"
            | "use"
            | "weak"
            | "where"
            | "while"
            | "with"
            | "True"
            | "False"
            | "None"
    )
}
