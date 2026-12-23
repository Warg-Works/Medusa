//! Recognize syntax over the raw tokens, leaving trivia and erroneous bytes in the tree.

use crate::tree::{Builder, NodeKind, RawToken, TokenKind, Tree};
use report::{Diagnostic, Source, Span};
use std::sync::Arc;

const MAX_NEST: usize = 128;

/// A parser position at which a node may gather the subtrees produced since it.
#[derive(Clone, Copy)]
struct Mark {
    roots: usize,
    start: usize,
}

/// A raw token that participates in parsing, together with its line's indentation.
struct Significant {
    raw: usize,
    indent: u32,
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

pub(crate) fn parse(source: &Arc<Source>, raw: Vec<RawToken>) -> (Tree, Vec<Diagnostic>) {
    let significant = significant(source.text(), &raw);
    let closes = closing_brackets(source.text(), &raw, &significant);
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
    parser.skip_lines();
    while parser.kind().is_some() {
        parser.line(true);
        parser.skip_lines();
    }
    parser
        .builder
        .finish(0, NodeKind::File, 0..parser.raw.len());
    (parser.builder.tree(source, parser.raw), parser.diagnostics)
}

impl Parser<'_> {
    fn line(&mut self, file: bool) {
        self.failed = false;
        let mark = self.mark();
        let kind = match (file, self.text(), self.peek(1)) {
            (_, "fn", _) => {
                let indent = self.indent();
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

    fn suite(&mut self, parent: u32) {
        let mark = self.mark();
        self.bump();
        if !self.eol() {
            self.expected("an end of line");
            self.end_line();
        }
        self.skip_lines();
        if self.kind().is_some() && self.indent() > parent && self.enter() {
            while self.kind().is_some() && self.indent() > parent {
                self.line(false);
                self.skip_lines();
            }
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
        self.depth -= 1;
    }

    fn atom(&mut self) {
        let mark = self.mark();
        let kind = match (self.kind(), self.text()) {
            (Some(TokenKind::Word), "True" | "False" | "None")
            | (Some(TokenKind::Number | TokenKind::String), _) => NodeKind::Literal,
            (Some(TokenKind::Word), _) => NodeKind::Name,
            (_, "(") => return self.delimited("(", ")", NodeKind::Paren),
            (_, "[") => return self.delimited("[", "]", NodeKind::List),
            _ => {
                self.expected("an expression");
                return;
            }
        };
        self.bump();
        self.finish(mark, kind);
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
            self.expression(0);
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
            .map_or("", |token| token_text(self.source.text(), token))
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

    fn indent(&self) -> u32 {
        self.significant[self.cursor].indent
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
            "end of line".to_string()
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

fn token_text<'a>(text: &'a str, token: &RawToken) -> &'a str {
    &text[token.start as usize..token.end as usize]
}

fn significant(text: &str, tokens: &[RawToken]) -> Vec<Significant> {
    let mut significant = Vec::new();
    let mut begins_line = true;
    let mut indent = 0;
    for (raw, token) in tokens.iter().enumerate() {
        if begins_line && token.kind == TokenKind::Space {
            indent = token.end - token.start;
        }
        if !token.kind.trivia() || token.kind == TokenKind::Newline {
            significant.push(Significant { raw, indent });
        }
        begins_line = token_text(text, token).ends_with('\n');
        if begins_line {
            indent = 0;
        }
    }
    significant
}

fn closing_brackets(text: &str, raw: &[RawToken], significant: &[Significant]) -> Vec<usize> {
    let mut paired = vec![0; significant.len()];
    let mut opened = Vec::new();
    for (index, item) in significant.iter().enumerate() {
        let token = token_text(text, &raw[item.raw]);
        match token {
            "(" => opened.push((index, ")")),
            "[" => opened.push((index, "]")),
            "{" => opened.push((index, "}")),
            ")" | "]" | "}" => {
                if let Some((open, close)) = opened.pop()
                    && token == close
                {
                    paired[open] = index;
                }
            }
            _ => {}
        }
    }
    paired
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
