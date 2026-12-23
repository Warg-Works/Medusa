//! Parse the executable lines and blocks that can appear inside a declaration.

use super::{Lines, Mark, Parser, reserved};
use crate::tree::{NodeKind, TokenKind};

impl Parser<'_> {
    pub(super) fn statement(&mut self, mark: Mark, indent: u32) -> NodeKind {
        use NodeKind::*;
        match (self.text(), self.peek(1)) {
            ("pass", _) => {
                self.bump();
                self.end_line();
                Pass
            }
            ("return", _) => {
                self.bump();
                if !self.eol() {
                    self.statement_value(indent);
                }
                Return
            }
            ("if", _) => {
                self.bump();
                self.expression(0);
                self.header_end(Lines::Body, indent);
                while self.at_branch(indent, "elif") {
                    let branch = self.mark();
                    self.bump();
                    self.expression(0);
                    self.header_end(Lines::Body, indent);
                    self.finish(branch, ElseIf);
                }
                if self.at_branch(indent, "else") {
                    let branch = self.mark();
                    self.bump();
                    self.header_end(Lines::Body, indent);
                    self.finish(branch, Else);
                }
                If
            }
            ("loop", _) => {
                self.bump();
                self.header_end(Lines::Body, indent);
                Loop
            }
            ("for", _) | ("parallel", "for") => {
                self.eat("parallel");
                self.bump();
                self.expression(6);
                if self.require("in") {
                    self.expression(0);
                }
                self.header_end(Lines::Body, indent);
                For
            }
            ("match", _) => {
                self.bump();
                self.expression(0);
                self.header_end(Lines::Arms, indent);
                Match
            }
            ("task_group" | "parallel" | "unsafe", _) => {
                self.bump();
                self.header_end(Lines::Body, indent);
                Scope
            }
            ("on", _) if !matches!(self.peek(1), ":" | "=" | "(" | "." | "[") => {
                self.bump();
                self.path_index();
                self.header_end(Lines::Body, indent);
                Scope
            }
            (word, ":") if self.kind() == Some(TokenKind::Word) && !reserved(word) => {
                self.name();
                self.bump();
                self.type_expr();
                if self.eat("=") {
                    self.statement_value(indent);
                } else {
                    self.end_line();
                }
                Field
            }
            _ => {
                self.value_list();
                if !self.failed && (self.eat("=") || self.augmented_assignment()) {
                    self.statement_value(indent);
                    Assignment
                } else if self.builder_suite(mark, indent) {
                    // The caller encloses the expression and suite with this kind.
                    Builder
                } else {
                    self.end_line();
                    Expression
                }
            }
        }
    }

    pub(super) fn arm(&mut self, indent: u32) -> NodeKind {
        if self.require("case") {
            self.expression(1);
            if self.eat("if") {
                self.expression(0);
            }
        }
        self.header_end(Lines::Body, indent);
        NodeKind::Arm
    }

    fn at_branch(&self, indent: u32, word: &str) -> bool {
        self.text() == word && self.indent(indent) == indent
    }

    fn statement_value(&mut self, indent: u32) {
        let mark = self.mark();
        self.value_list();
        if self.builder_suite(mark, indent) {
            self.finish(mark, NodeKind::Builder);
        } else {
            self.end_line();
        }
    }

    fn builder_suite(&mut self, mark: Mark, indent: u32) -> bool {
        if !self.failed
            && self.text() == ":"
            && self.raw[mark.start].kind == TokenKind::Word
            && self.raw[self.consumed - 1].text(self.source.text()) == ")"
        {
            self.suite(Lines::Body, indent);
            true
        } else {
            false
        }
    }

    fn value_list(&mut self) {
        self.expression(0);
        while !self.failed && self.eat(",") {
            self.expression(0);
        }
    }

    fn augmented_assignment(&mut self) -> bool {
        if matches!(
            self.text(),
            "+=" | "-="
                | "*="
                | "/="
                | "//="
                | "%="
                | "@="
                | "**="
                | "&="
                | "|="
                | "^="
                | "<<="
                | ">>="
        ) {
            self.bump();
            true
        } else {
            false
        }
    }
}
