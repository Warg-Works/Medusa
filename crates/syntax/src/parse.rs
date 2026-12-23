//! Recognize syntax over the raw tokens, leaving trivia and erroneous bytes in the tree.

use crate::MAX_NEST;
use crate::layout::Significant;
use crate::tree::{Builder, NodeKind, RawToken, TokenKind, Tree};
use report::{Diagnostic, Source, Span};
use std::sync::Arc;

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
        depth: 0,
        failed: false,
        diagnostics: Vec::new(),
        builder: Builder::default(),
    };
    parser.lines(true, 0);
    parser
        .builder
        .finish(0, NodeKind::File, 0..parser.raw.len());
    (parser.builder.tree(source, parser.raw), parser.diagnostics)
}

impl Parser<'_> {
    fn lines(&mut self, file: bool, indent: u32) {
        self.skip_lines();
        let mut unexpected = false;
        while self.kind().is_some() {
            let actual = self.indent(indent);
            if actual < indent {
                break;
            }
            if actual > indent && !unexpected {
                self.indent_error("Unexpected indentation without a block header");
            }
            unexpected = actual > indent;
            self.line(file, indent);
            self.skip_lines();
        }
    }

    fn line(&mut self, file: bool, indent: u32) {
        self.failed = false;
        let mark = self.mark();
        if self.kind() == Some(TokenKind::Doc) && !self.document(file, indent) {
            return;
        }
        let kind = match (file, self.text(), self.peek(1)) {
            (_, "fn", _) => {
                self.bump();
                self.name();
                self.delimited("(", ")", NodeKind::Parameters);
                if self.text() == ":" {
                    self.suite(indent);
                } else if self.eat("=") {
                    self.expression(0);
                    self.end_line();
                } else {
                    self.expected("':' or '='");
                    self.end_line();
                }
                NodeKind::Function
            }
            (true, "record" | "enum", _) => {
                let kind = if self.text() == "record" {
                    NodeKind::Record
                } else {
                    NodeKind::Enum
                };
                self.bump();
                self.name();
                self.header_end(indent);
                kind
            }
            (false, "loop", _) => {
                self.bump();
                self.header_end(indent);
                NodeKind::Loop
            }
            (_, _, "=") if self.kind() == Some(TokenKind::Word) => {
                self.bump();
                self.bump();
                self.expression(0);
                self.end_line();
                if file {
                    NodeKind::Constant
                } else {
                    NodeKind::Assignment
                }
            }
            (false, "pass", _) => {
                self.bump();
                self.end_line();
                NodeKind::Pass
            }
            (false, _, _) => {
                self.expression(0);
                self.end_line();
                NodeKind::Expression
            }
            (true, _, _) => {
                self.expected("a declaration");
                self.end_line();
                NodeKind::Error
            }
        };
        self.finish(mark, kind);
    }

    fn document(&mut self, file: bool, indent: u32) -> bool {
        if !file {
            self.expected("a statement");
            self.bump();
            return false;
        }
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

    fn header_end(&mut self, indent: u32) {
        if self.text() == ":" {
            self.suite(indent);
        } else {
            self.expected("':'");
            self.end_line();
        }
    }

    fn suite(&mut self, parent: u32) {
        let mark = self.mark();
        let colon = self.token(0).unwrap().range();
        self.bump();
        if !self.eol() {
            self.expected("an end of line");
            self.end_line();
            self.finish(mark, NodeKind::Suite);
            return;
        }
        self.skip_lines();
        let expected = parent + 4;
        if self.kind().is_none() || self.indent(expected) <= parent {
            if !self.failed {
                self.diagnostics.push(
                    Diagnostic::error("M1006", "A block needs at least one statement")
                        .at(Span::new(self.source, colon))
                        .with_help("Write 'pass' for an empty operation."),
                );
            }
        } else if self.enter() {
            let indent = self.indent(expected);
            if indent != expected {
                self.indent_error("A block must be indented by 4 spaces");
            }
            self.lines(false, indent);
            self.depth -= 1;
        }
        self.finish(mark, NodeKind::Suite);
    }

    fn expression(&mut self, minimum: u8) {
        let mark = self.mark();
        if !self.enter() {
            return;
        }
        if matches!(self.text(), "-" | "+" | "~") {
            self.bump();
            self.expression(14);
            self.finish(mark, NodeKind::Prefix);
        } else {
            self.atom();
            self.postfix(mark);
        }
        while let Some((rank, kind)) =
            operator(self.text()).filter(|(rank, _)| !self.failed && *rank >= minimum)
        {
            loop {
                let power = self.text() == "**";
                self.bump();
                self.expression(if power { rank } else { rank + 1 });
                if kind == NodeKind::Range && self.text() == "step" {
                    let step = self.mark();
                    self.bump();
                    self.expression(rank + 1);
                    self.finish(step, NodeKind::Step);
                }
                if self.failed
                    || kind == NodeKind::Range
                    || operator(self.text()) != Some((rank, kind))
                {
                    break;
                }
            }
            self.finish(mark, kind);
            if kind == NodeKind::Range && matches!(self.text(), "to" | "to+") {
                self.error("M1018", "Parenthesize consecutive ranges".to_string());
            }
        }
        if minimum == 0 && !self.failed && self.eat("if") {
            self.expression(1);
            if self.eat("else") {
                self.expression(0);
            } else {
                self.expected("'else'");
            }
            self.finish(mark, NodeKind::Conditional);
        }
        self.depth -= 1;
    }

    fn atom(&mut self) {
        let mark = self.mark();
        let kind = match (self.kind(), self.text()) {
            (Some(TokenKind::BrokenString), _) => {
                self.failed = true;
                NodeKind::Error
            }
            (Some(TokenKind::Word), "True" | "False" | "None")
            | (Some(TokenKind::Number | TokenKind::String), _) => NodeKind::Literal,
            (Some(TokenKind::StringOpen), _) => return self.interpolated(),
            (Some(TokenKind::Word), _) => NodeKind::Name,
            (_, "(") => return self.delimited("(", ")", NodeKind::Paren),
            (_, "[") => return self.delimited("[", "]", NodeKind::List),
            (_, "{") => return self.delimited("{", "}", NodeKind::Set),
            _ => {
                self.expected("an expression");
                return;
            }
        };
        self.bump();
        self.finish(mark, kind);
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

    fn postfix(&mut self, base: Mark) {
        let first = self.cursor;
        while !self.failed {
            match self.text() {
                "." | "?." => {
                    let mark = self.mark();
                    self.bump();
                    self.name();
                    self.finish(mark, NodeKind::Member);
                }
                "(" => self.delimited("(", ")", NodeKind::Arguments),
                "[" => self.delimited("[", "]", NodeKind::Brackets),
                "?" => self.bump(),
                _ => break,
            }
        }
        if self.cursor != first {
            self.finish(base, NodeKind::Chain);
        }
    }

    fn delimited(&mut self, open: &str, close: &str, mut kind: NodeKind) {
        let start = self.mark();
        if self.text() != open {
            self.expected(open);
            return;
        }
        let outer = self.join_until;
        self.join_until = outer.max(self.closes[self.cursor]);
        self.bump();
        let mut comma = false;
        let empty = self.text() == close;
        while !self.failed && !self.eol() && self.text() != close {
            let before = self.cursor;
            let item = self.mark();
            self.expression(0);
            if matches!(kind, NodeKind::Set | NodeKind::Dict) {
                if self.eat(":") {
                    kind = NodeKind::Dict;
                    self.expression(0);
                    self.finish(item, NodeKind::Pair);
                } else if kind == NodeKind::Dict {
                    self.expected("':'");
                }
            }
            if self.cursor == before || !self.eat(",") {
                break;
            }
            comma = true;
        }
        self.join_until = outer;
        if !self.eat(close) {
            self.expected(close);
        }
        if kind == NodeKind::Paren && (comma || empty) {
            kind = NodeKind::Tuple;
        } else if kind == NodeKind::Set && empty {
            kind = NodeKind::Dict;
        }
        self.finish(start, kind);
    }

    fn enter(&mut self) -> bool {
        if self.depth == MAX_NEST {
            self.error(
                "M1013",
                "Syntax nests more than 128 levels deep".to_string(),
            );
            false
        } else {
            self.depth += 1;
            true
        }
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
        self.significant
            .get(self.cursor + n)
            .map(|token| &self.raw[token.raw])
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
            self.cursor += 1;
            while self.cursor < self.join_until
                && self.kind() == Some(TokenKind::Newline)
                && self.text() != ";"
            {
                self.cursor += 1;
            }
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

    fn name(&mut self) {
        if self.kind() == Some(TokenKind::Word) {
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
        matches!(self.kind(), None | Some(TokenKind::Newline))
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
        if self.failed {
            return;
        }
        self.failed = true;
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
        self.diagnostics
            .push(Diagnostic::error(code, message).at(Span::new(self.source, range)));
    }
}

fn operator(text: &str) -> Option<(u8, NodeKind)> {
    let rank = match text {
        "??" => 1,
        "or" => 2,
        "and" => 3,
        "to" | "to+" => return Some((6, NodeKind::Range)),
        "|" => 7,
        "^" => 8,
        "&" => 9,
        "<<" | ">>" => 10,
        "+" | "-" => 11,
        "*" | "/" | "//" | "%" | "@" => 12,
        "**" => 14,
        _ => return None,
    };
    Some((rank, NodeKind::Binary))
}
