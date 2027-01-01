//! Parse file and member declarations, including their signatures and annotations.

use super::{Lines, Parser};
use crate::tree::{NodeKind, TokenKind};

impl Parser<'_> {
    pub(super) fn declaration(&mut self, context: Lines, indent: u32) -> NodeKind {
        use NodeKind::*;
        let member = context == Lines::Members;
        while self.text() == "@" && !self.failed {
            self.attribute();
            let end = self.raw[self.consumed - 1].end;
            if !self.eol() {
                self.end_line();
            }
            self.skip_lines();
            if self.kind().is_none() || self.indent(indent) != indent {
                self.error_at(
                    "M1012",
                    "Expected a declaration after the attribute, found end of the line".into(),
                    end..end,
                );
                return Error;
            }
        }
        if self.kind() == Some(TokenKind::Word)
            && self.peek(1) == ":"
            && self.eol_at(self.after(self.after(self.cursor)))
            && (visibility(self.text()) || (member && !super::reserved(self.text())))
        {
            self.name();
            self.suite(context, indent);
            return Group;
        }
        if visibility(self.text()) && self.word_follows() {
            self.modifier();
        }
        if member && self.text() == "override" && self.word_follows() {
            self.modifier();
        }
        if member
            && (access(self.text()) || matches!(self.text(), "static" | "instance"))
            && self.word_follows()
        {
            self.modifier();
        }
        match self.text() {
            "fn" | "async" | "comptime" | "unsafe" => {
                self.function(member, indent);
                Function
            }
            "extern" if self.peek(1) != ":" && self.peek(1) != "=" => {
                self.function(member, indent);
                Function
            }
            "record" | "component" | "trait" => self.data(indent),
            "enum" => {
                self.bump();
                self.name();
                self.generics();
                if self.eat("as") {
                    self.type_expr();
                }
                self.header_end(Lines::Enum, indent);
                Enum
            }
            "alias" => self.type_declaration(false, indent),
            "type" if self.word_follows() => self.type_declaration(member, indent),
            "impl" if !matches!(self.peek(1), ":" | "=") => {
                self.bump();
                self.generics();
                self.type_expr();
                if self.require("for") {
                    self.type_expr();
                }
                if self.text() == "where" {
                    let predicate = self.mark();
                    self.bump();
                    self.expression(0);
                    self.finish(predicate, Predicate);
                }
                self.header_end(Lines::Members, indent);
                Impl
            }
            "import" | "from" if !member => {
                let from = self.eat("from");
                if !from {
                    self.bump();
                }
                self.path();
                if from {
                    if self.require("import") {
                        self.names();
                    }
                } else if self.eat("as") {
                    self.name();
                }
                self.end_line();
                Import
            }
            "pass" if member => {
                self.bump();
                self.end_line();
                Pass
            }
            "where" if member => {
                self.predicate(indent);
                self.end_line();
                Predicate
            }
            "use" | "delegate" if member => self.member_directive(),
            "include" | "rename" if member && self.word_follows() => self.member_directive(),
            _ if self.kind() == Some(TokenKind::Word) && matches!(self.peek(1), ":" | "=") => {
                self.name();
                if self.eat(":") {
                    self.type_expr();
                    if member {
                        if self.eat("=") {
                            self.expression(0);
                        }
                        self.end_line();
                        return Field;
                    }
                }
                if self.require("=") {
                    if member && self.eat("record") {
                        self.header_end(Lines::Members, indent);
                        return Binding;
                    }
                    self.expression(0);
                }
                self.end_line();
                if member { Binding } else { Constant }
            }
            _ => {
                self.expected(if member { "a member" } else { "a declaration" });
                self.end_line();
                Error
            }
        }
    }

    fn function(&mut self, member: bool, indent: u32) {
        let external = self.eat("extern");
        if external {
            self.abi();
        } else if matches!(self.text(), "async" | "comptime" | "unsafe") {
            self.bump();
        }
        if self.require("fn") {
            let main = self.text() == "main";
            self.checked_name(true);
            self.generics();
            self.parameters(main);
            if self.eat("->") {
                self.type_expr();
            }
            while !self.failed && (self.text() == "where" || self.continue_line(indent, &["where"]))
            {
                self.contract();
            }
        }
        if self.text() == ":" {
            self.suite(Lines::Body, indent);
        } else if self.eat("=") {
            self.expression(0);
            self.end_line();
        } else if external || member {
            self.end_line();
        } else {
            self.expected("':' or '='");
            self.header_end(Lines::Body, indent);
        }
    }

    fn contract(&mut self) {
        let mark = self.mark();
        self.bump();
        if self.text() == "effects" && self.word_follows() {
            self.bump();
            self.names();
        } else if self.text() == "return" || self.borrows_path() {
            if !self.eat("return") {
                self.path();
            }
            if self.require("borrows") && !self.eat("none") {
                loop {
                    self.path();
                    if self.failed || !self.eat(",") {
                        break;
                    }
                }
            }
        } else {
            self.expression(0);
        }
        self.finish(mark, NodeKind::Contract);
    }

    fn borrows_path(&self) -> bool {
        let mut at = self.cursor;
        while self
            .token_at(at)
            .is_some_and(|token| token.kind == TokenKind::Word)
        {
            at = self.after(at);
            match self
                .token_at(at)
                .map(|token| token.text(self.source.text()))
            {
                Some("borrows") => return true,
                Some(".") => at = self.after(at),
                _ => break,
            }
        }
        false
    }

    fn data(&mut self, indent: u32) -> NodeKind {
        let (kind, bases) = match self.text() {
            "record" => (NodeKind::Record, "inherit"),
            "component" => (NodeKind::Component, "implements"),
            _ => (NodeKind::Trait, "requires"),
        };
        self.bump();
        self.name();
        self.generics();
        if self.eat(bases) {
            loop {
                self.type_expr();
                if self.failed || !self.eat(",") {
                    break;
                }
            }
        }
        self.header_end(Lines::Members, indent);
        kind
    }

    fn type_declaration(&mut self, member: bool, indent: u32) -> NodeKind {
        let alias = self.eat("alias");
        if !alias {
            self.bump();
        }
        self.name();
        self.generics();
        if self.eat("=") {
            self.type_expr();
        } else if !alias && self.eat(":") {
            self.type_expr();
            if !member || self.text() == ":" {
                self.header_end(Lines::Predicates, indent);
                return NodeKind::Type;
            }
        } else if alias || !member {
            self.expected("'='");
        }
        self.end_line();
        if alias {
            NodeKind::Alias
        } else {
            NodeKind::Type
        }
    }

    pub(super) fn predicate(&mut self, indent: u32) {
        if self.require("where") {
            self.expression(0);
            while !self.failed && self.continue_line(indent, &["and"]) {
                self.bump();
                self.expression(0);
            }
        }
    }

    pub(super) fn variant(&mut self) -> NodeKind {
        self.name();
        if self.text() == "(" {
            self.parameters(false);
        } else if self.eat("=") {
            self.expression(0);
        }
        self.end_line();
        NodeKind::Variant
    }

    fn member_directive(&mut self) -> NodeKind {
        use NodeKind::*;
        let kind = match self.text() {
            "use" => Use,
            "include" => Include,
            "rename" => Rename,
            _ => Delegate,
        };
        self.bump();
        self.path();
        if (kind == Delegate && self.eat("to"))
            || (matches!(kind, Rename | Delegate) && self.require("as"))
        {
            self.name();
        }
        self.end_line();
        kind
    }

    fn generics(&mut self) {
        if self.text() == "[" {
            self.signature_group("[", "]", NodeKind::Generics, |parser| {
                parser.signature_items("]", Self::generic);
            });
        }
    }

    fn generic(&mut self) {
        let mark = self.mark();
        let pack = self.eat("*");
        self.name();
        if !pack {
            if self.eat(":") {
                self.type_bound();
            }
            if self.eat("=") {
                self.type_or_value();
            }
        }
        self.finish(mark, NodeKind::Generic);
    }

    fn parameters(&mut self, main: bool) {
        self.signature_group("(", ")", NodeKind::Parameters, |parser| {
            if main && parser.text() == "target" && parser.peek(1) == "=" {
                parser.bump();
                parser.bump();
                if matches!(parser.text(), "cpu" | "gpu" | "hybrid") {
                    parser.bump();
                } else {
                    parser.expected("a target policy");
                }
            } else {
                parser.signature_items(")", Self::parameter);
            }
        });
    }

    fn signature_group(
        &mut self,
        open: &str,
        close: &str,
        kind: NodeKind,
        contents: impl FnOnce(&mut Self),
    ) {
        let mark = self.mark();
        if let Some((outer, pair)) = self.open_group(open) {
            contents(self);
            self.close_group(close, outer, pair);
        }
        self.finish(mark, kind);
    }

    fn signature_items(&mut self, close: &str, item: fn(&mut Self)) {
        while !self.failed && !self.eol() && self.text() != close {
            item(self);
            if !self.eat(",") {
                break;
            }
        }
    }

    fn parameter(&mut self) {
        let mark = self.mark();
        while self.text() == "@" && !self.failed {
            self.attribute();
        }
        let pack = self.eat("*");
        if !(self.eat("/") || (pack && matches!(self.text(), "," | ")"))) {
            if !pack && (access(self.text()) || self.text() == "copy") && self.word_follows() {
                self.bump();
            }
            self.name();
            if self.require(":") {
                if pack && self.text() == "*" {
                    self.pack();
                } else {
                    self.type_expr();
                }
            }
            if !pack && self.eat("=") {
                self.expression(0);
            }
        }
        self.finish(mark, NodeKind::Parameter);
    }

    fn attribute(&mut self) {
        let mark = self.mark();
        self.bump();
        self.path();
        if self.text() == "(" {
            self.delimited("(", ")", NodeKind::Arguments);
        }
        self.finish(mark, NodeKind::Attribute);
    }

    fn modifier(&mut self) {
        let mark = self.mark();
        self.bump();
        self.finish(mark, NodeKind::Modifier);
    }

    fn names(&mut self) {
        loop {
            self.name();
            if self.failed || !self.eat(",") {
                break;
            }
        }
    }

    pub(super) fn abi(&mut self) {
        if self.kind() == Some(TokenKind::String) {
            self.bump();
        } else {
            self.expected("an ABI string");
        }
    }

    pub(super) fn word_follows(&self) -> bool {
        self.token(1)
            .is_some_and(|token| token.kind == TokenKind::Word)
    }
}

fn visibility(word: &str) -> bool {
    matches!(word, "public" | "private" | "internal")
}

pub(super) fn access(word: &str) -> bool {
    matches!(word, "read" | "write" | "owned")
}
