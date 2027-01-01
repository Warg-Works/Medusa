//! Parse binding, destructuring, literal and range patterns.

use super::{Parser, reserved};
use crate::tree::{NodeKind, TokenKind};

impl Parser<'_> {
    pub(super) fn pattern(&mut self) {
        if !self.enter_form() {
            return;
        }
        let mark = self.mark();
        self.pattern_atom();
        if !self.failed && self.eat("|") {
            loop {
                self.pattern_atom();
                if self.failed || !self.eat("|") {
                    break;
                }
            }
            self.finish(mark, NodeKind::Alternatives);
        }
        self.depth -= 1;
    }

    fn pattern_atom(&mut self) {
        use NodeKind::*;
        let mark = self.mark();
        match (self.kind(), self.text()) {
            (_, "(") => self.pattern_group(Tuple),
            (Some(TokenKind::Number), _) | (_, "-") => {
                self.signed_number();
                if !self.failed && matches!(self.text(), "to" | "to+") {
                    self.bump();
                    self.signed_number();
                    self.finish(mark, Range);
                }
            }
            (Some(TokenKind::String), _) | (_, "True" | "False" | "None") => {
                self.bump();
                self.finish(mark, Literal);
            }
            (_, "_") => {
                self.bump();
                self.finish(mark, Name);
            }
            (Some(TokenKind::Word), word) if !reserved(word) => {
                if matches!(self.peek(1), "." | "(") {
                    self.path();
                    if !self.failed && self.text() == "(" {
                        self.pattern_group(Arguments);
                        self.finish(mark, Destructure);
                    }
                } else {
                    self.bump();
                    self.finish(mark, Name);
                }
            }
            (Some(TokenKind::BrokenString), _) => {
                self.bump();
                self.failed = true;
            }
            _ => self.expected("a pattern"),
        }
    }

    fn signed_number(&mut self) {
        let mark = self.mark();
        let negative = self.eat("-");
        if self.kind() != Some(TokenKind::Number) {
            self.expected("a number");
            return;
        }
        let number = self.mark();
        self.bump();
        self.finish(number, NodeKind::Literal);
        if negative {
            self.finish(mark, NodeKind::Prefix);
        }
    }

    fn pattern_group(&mut self, mut kind: NodeKind) {
        let mark = self.mark();
        if let Some((outer, pair)) = self.open_group("(") {
            let mut tuple = self.text() == ")";
            if kind == NodeKind::Tuple && tuple {
                self.expected("a pattern");
            }
            while !self.failed && !self.eol() && self.text() != ")" {
                let argument = self.mark();
                let named = self.kind() == Some(TokenKind::Word) && self.peek(1) == "=";
                if named {
                    self.name();
                    self.bump();
                }
                self.pattern();
                if named {
                    self.finish(argument, NodeKind::Argument);
                    tuple = true;
                }
                if !self.eat(",") {
                    break;
                }
                tuple = true;
            }
            self.close_group(")", outer, pair);
            if kind == NodeKind::Tuple && !tuple && !self.failed {
                kind = NodeKind::Paren;
            }
        }
        self.finish(mark, kind);
    }
}
