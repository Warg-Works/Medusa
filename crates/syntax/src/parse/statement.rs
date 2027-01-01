//! Parse the executable lines and blocks that can appear inside a declaration.

use super::{Lines, Mark, Parser, reserved};
use crate::tree::{NodeKind, Pending, TokenKind};

/// What the enclosing statement allows after its first value.
#[derive(Clone, Copy)]
enum ValueTail {
    Return,
    Binder { list: bool },
    Assignment,
    Augmented,
}

impl Parser<'_> {
    pub(super) fn statement(&mut self, mark: Mark, indent: u32) -> NodeKind {
        use NodeKind::*;
        match (self.text(), self.peek(1)) {
            ("pass" | "continue" | "discard", _) => {
                let kind = match self.text() {
                    "continue" => Continue,
                    "discard" => Discard,
                    _ => Pass,
                };
                self.bump();
                self.end_line();
                kind
            }
            ("return", _) => {
                self.bump();
                if !self.eol() {
                    self.statement_value(indent, ValueTail::Return);
                }
                Return
            }
            ("break" | "defer", _) => {
                let kind = if self.eat("break") {
                    Break
                } else {
                    self.bump();
                    Defer
                };
                if !self.eol() || kind == Defer {
                    self.expression(0);
                }
                self.end_line();
                kind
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
                self.loop_block(indent);
                Loop
            }
            ("while", _) => {
                self.bump();
                self.expression(0);
                self.header_end(Lines::Body, indent);
                While
            }
            ("for", _) | ("parallel", "for") => {
                self.for_block(indent);
                For
            }
            ("match", _) => {
                self.match_block(indent, false);
                Match
            }
            ("task_group" | "parallel" | "unsafe", _) => {
                self.bump();
                self.header_end(Lines::Body, indent);
                Scope
            }
            ("on", _) if self.word_follows() && !self.expression_operator_follows() => {
                self.bump();
                self.path_index();
                self.header_end(Lines::Body, indent);
                Scope
            }
            ("checked", "borrow") => {
                self.bump();
                self.bump();
                self.header_end(Lines::Body, indent);
                Scope
            }
            ("with", _) | ("async", "with") => {
                self.eat("async");
                self.bump();
                self.expression(0);
                if self.require("as") {
                    self.name();
                }
                self.header_end(Lines::Body, indent);
                Scope
            }
            (word, ":") if self.kind() == Some(TokenKind::Word) && !reserved(word) => {
                self.name();
                self.bump();
                self.type_expr();
                if self.eat("=") {
                    self.statement_value(indent, ValueTail::Binder { list: false });
                } else {
                    self.end_line();
                }
                Field
            }
            _ => {
                let multiple = self.value_list();
                let plain = self.text() == "=";
                if !self.failed && (self.eat("=") || self.augmented_assignment()) {
                    let binder = plain
                        && !multiple
                        && self
                            .builder
                            .roots_since(mark.roots)
                            .next()
                            .is_some_and(|node| node.kind == Name);
                    self.validate_targets(mark, plain, multiple);
                    let tail = if binder {
                        ValueTail::Binder { list: true }
                    } else if plain {
                        ValueTail::Assignment
                    } else {
                        ValueTail::Augmented
                    };
                    self.statement_value(indent, tail);
                    Assignment
                } else if !multiple && self.builder_suite(mark, indent) {
                    // The caller encloses the expression and suite with this kind.
                    Builder
                } else {
                    if multiple {
                        self.expected("'=' after assignment targets");
                    }
                    self.end_line();
                    Expression
                }
            }
        }
    }

    pub(super) fn arm(&mut self, indent: u32, values: bool) -> NodeKind {
        if self.require("case") {
            self.pattern();
            if self.eat("if") {
                self.guard();
            }
        }
        if values {
            if self.require("=>") {
                self.expression(0);
            }
            self.end_line();
        } else {
            self.header_end(Lines::Body, indent);
        }
        NodeKind::Arm
    }

    fn for_block(&mut self, indent: u32) {
        let parallel = self.eat("parallel");
        self.bump();
        self.pattern();
        if self.require("in") {
            self.expression(0);
            if parallel && !self.failed {
                if self.eat("on") {
                    self.path_index();
                }
                if self.text() == "reduce" {
                    self.reduction();
                }
            }
        }
        self.header_end(Lines::Body, indent);
    }

    fn reduction(&mut self) {
        let mark = self.mark();
        self.bump();
        if let Some((outer, pair)) = self.open_group("(") {
            self.name();
            if self.require(",") {
                self.path();
                if self.require(",") {
                    self.expression(0);
                }
            }
            self.close_group(")", outer, pair);
        }
        self.finish(mark, NodeKind::Reduction);
    }

    fn match_block(&mut self, indent: u32, values: bool) {
        self.bump();
        self.expression(0);
        self.header_end(Lines::Arms { values }, indent);
    }

    fn loop_block(&mut self, indent: u32) {
        self.bump();
        self.header_end(Lines::Body, indent);
    }

    fn at_branch(&self, indent: u32, word: &str) -> bool {
        self.text() == word && self.indent(indent) == indent
    }

    fn statement_value(&mut self, indent: u32, tail: ValueTail) {
        if self.failed {
            self.end_line();
            return;
        }
        let mark = self.mark();
        let block = matches!(tail, ValueTail::Return | ValueTail::Binder { .. });
        if block {
            match self.text() {
                "loop" => {
                    self.loop_block(indent);
                    self.finish(mark, NodeKind::Loop);
                    return;
                }
                "match" => {
                    self.match_block(indent, true);
                    self.finish(mark, NodeKind::Match);
                    return;
                }
                "async" | "move" | "fn"
                    if matches!(tail, ValueTail::Binder { .. }) && self.starts_block_function() =>
                {
                    self.eat("async");
                    self.eat("move");
                    self.bump();
                    self.binders();
                    if self.eat("->") {
                        self.type_expr();
                    }
                    self.header_end(Lines::Body, indent);
                    self.finish(mark, NodeKind::Function);
                    return;
                }
                _ => {}
            }
        }
        self.expression(0);
        if block && self.builder_suite(mark, indent) {
            self.finish(mark, NodeKind::Builder);
            return;
        }
        if matches!(
            tail,
            ValueTail::Assignment | ValueTail::Binder { list: true }
        ) {
            self.more_values();
        }
        self.end_line();
    }

    fn starts_block_function(&self) -> bool {
        matches!(
            (self.text(), self.peek(1), self.peek(2)),
            ("fn", ..) | ("async" | "move", "fn", _) | ("async", "move", "fn")
        )
    }

    fn builder_suite(&mut self, mark: Mark, indent: u32) -> bool {
        if !self.failed && self.text() == ":" && self.is_builder_call(mark) {
            self.suite(Lines::Body, indent);
            true
        } else {
            false
        }
    }

    fn value_list(&mut self) -> bool {
        self.expression(0);
        self.more_values()
    }

    fn more_values(&mut self) -> bool {
        let mut multiple = false;
        while !self.failed && self.eat(",") {
            multiple = true;
            self.expression(0);
        }
        multiple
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

    fn is_builder_call(&self, mark: Mark) -> bool {
        use NodeKind::*;
        let mut roots = self.builder.roots_since(mark.roots);
        let Some(node) = roots
            .next()
            .filter(|node| node.kind == Chain && roots.next().is_none())
        else {
            return false;
        };
        let mut parts = self.builder.children(node).peekable();
        if parts.next().is_none_or(|head| head.kind != Name) || !self.chain_is_contiguous(node) {
            return false;
        }
        while parts.next_if(|part| self.dot_member(part)).is_some() {}
        parts.next_if(|part| part.kind == Brackets);
        parts.next().is_some_and(|part| part.kind == Arguments) && parts.next().is_none()
    }

    fn validate_targets(&mut self, mark: Mark, plain: bool, multiple: bool) {
        let bad = self.builder.roots_since(mark.roots).find(|node| {
            if plain {
                !self.is_target(node)
            } else {
                multiple || !self.is_place(node)
            }
        });
        if let Some(node) = bad {
            let range = self.raw[node.tokens.start].start..self.raw[node.tokens.end - 1].end;
            self.error_at(
                "M1016",
                "Cannot assign to this expression".to_string(),
                range,
            );
        }
    }

    fn is_target(&self, node: &Pending) -> bool {
        use NodeKind::*;
        match node.kind {
            Name => true,
            Tuple | Paren => self.target_items(node),
            Chain if self.is_place(node) => true,
            Chain => {
                let mut parts = self.builder.children(node).peekable();
                if parts.next().is_none_or(|head| !self.is_place(head))
                    || !self.chain_is_contiguous(node)
                {
                    return false;
                }
                while parts.next_if(|part| self.dot_member(part)).is_some() {}
                parts
                    .next()
                    .is_some_and(|part| part.kind == Arguments && self.target_items(part))
                    && parts.next().is_none()
            }
            _ => false,
        }
    }

    fn target_items(&self, node: &Pending) -> bool {
        let mut children = self.builder.children(node);
        children.clone().next().is_some()
            && children.all(|part| {
                if part.kind == NodeKind::Argument {
                    let mut values = self.builder.children(part);
                    values.next().is_some_and(|value| self.is_target(value))
                        && values.next().is_none()
                } else {
                    self.is_target(part)
                }
            })
    }

    fn is_place(&self, node: &Pending) -> bool {
        use NodeKind::*;
        match node.kind {
            Name => self.raw[node.tokens.start].text(self.source.text()) != "_",
            Chain => {
                let mut parts = self.builder.children(node);
                parts
                    .next()
                    .is_some_and(|head| head.kind == Name && self.is_place(head))
                    && parts.all(|part| part.kind == Brackets || self.dot_member(part))
                    && self.chain_is_contiguous(node)
            }
            _ => false,
        }
    }

    fn dot_member(&self, node: &Pending) -> bool {
        node.kind == NodeKind::Member && self.raw[node.tokens.start].text(self.source.text()) == "."
    }

    fn chain_is_contiguous(&self, node: &Pending) -> bool {
        // Propagation tokens appear between or after the child nodes, not as children.
        let mut end = node.tokens.start;
        for part in self.builder.children(node) {
            if !self.raw[end..part.tokens.start]
                .iter()
                .all(|token| token.kind.trivia())
            {
                return false;
            }
            end = part.tokens.end;
        }
        end == node.tokens.end
    }
}
