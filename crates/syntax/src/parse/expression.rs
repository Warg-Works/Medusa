//! Parse ranked expressions and the forms that only appear in their delimiters.

use super::{Mark, Parser, declaration::access, reserved};
use crate::tree::{NodeKind, Pending, TokenKind};
use report::{Diagnostic, Span};

const FALLBACK: u8 = 1;
const COMPARE: u8 = 5;
const RANGE: u8 = 6;
const POWER: u8 = 14;

/// The immediate grammar of a delimiter's items; nested delimiters choose their own mode.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Mode {
    Value,
    Index,
    IndexItem,
    PlaceIndex,
    WriteArgument,
    Shape,
    Type,
    TypeBound,
    CallableParameter,
    Binder,
}

impl Mode {
    fn is_type(self) -> bool {
        matches!(self, Self::Type | Self::TypeBound)
    }

    fn type_items(self) -> bool {
        matches!(
            self,
            Self::Index | Self::WriteArgument | Self::Shape | Self::Type | Self::TypeBound
        )
    }
}

impl Parser<'_> {
    pub(super) fn expression(&mut self, minimum: u8) {
        self.form(minimum, Mode::Value);
    }

    pub(super) fn delimited(&mut self, open: &str, close: &str, kind: NodeKind) {
        self.group(open, close, kind, Mode::Value);
    }

    pub(super) fn type_expr(&mut self) {
        self.form(0, Mode::Type);
    }

    pub(super) fn type_bound(&mut self) {
        self.form(0, Mode::TypeBound);
    }

    pub(super) fn type_or_value(&mut self) {
        self.form(0, Mode::Index);
    }

    fn form(&mut self, minimum: u8, mode: Mode) {
        self.form_with_closure(minimum, mode, true);
    }

    pub(super) fn guard(&mut self) {
        self.form_with_closure(0, Mode::Value, false);
    }

    fn form_with_closure(&mut self, minimum: u8, mode: Mode, closure: bool) {
        self.ranked_form(minimum, mode, closure, minimum == 0);
    }

    fn ranked_form(&mut self, minimum: u8, mode: Mode, closure: bool, type_item: bool) {
        let mark = self.mark();
        let direct_index_item = mode == Mode::IndexItem;
        let mode = if direct_index_item { Mode::Index } else { mode };
        if minimum == 0 && !mode.is_type() && closure && self.starts_closure() {
            if self.enter_nesting() {
                self.closure(mark);
                self.depth -= 1;
            }
        } else {
            self.operand(mark, minimum, mode, direct_index_item, type_item);
            self.infix(mark, minimum, mode, type_item);
            if minimum == 0 && !mode.is_type() && !self.failed && self.eat("if") {
                if !self.enter_nesting() {
                    return;
                }
                self.expression(FALLBACK);
                if self.require("else") {
                    self.form_with_closure(0, Mode::Value, closure);
                }
                self.depth -= 1;
                self.finish(mark, NodeKind::Conditional);
            }
        }
    }

    fn operand(
        &mut self,
        mark: Mark,
        minimum: u8,
        mode: Mode,
        direct_index_item: bool,
        type_item: bool,
    ) {
        let shared_type = matches!(self.text(), "shared" | "weak")
            && (mode.is_type() || (type_item && self.shared_type_tail(mode)));
        match self.text() {
            "to" | "to+" if mode == Mode::Index && minimum <= RANGE => self.range(mark, mode),
            "not" if minimum <= COMPARE && !mode.is_type() => {
                if !self.enter_nesting() {
                    return;
                }
                self.bump();
                self.form(COMPARE, mode);
                self.depth -= 1;
                self.finish(mark, NodeKind::Prefix);
            }
            word if !mode.is_type() && prefix(word) && !shared_type => {
                let borrow = word == "borrow";
                if !self.enter_nesting() {
                    return;
                }
                self.bump();
                if borrow && matches!(self.text(), "read" | "write") {
                    self.bump();
                }
                self.form(POWER, mode);
                self.depth -= 1;
                self.finish(mark, NodeKind::Prefix);
            }
            _ => {
                let write_in_index = direct_index_item && self.text() == "write";
                let type_name = mode.is_type()
                    && self.kind() == Some(TokenKind::Word)
                    && (!reserved(self.text()) || matches!(self.text(), "shared" | "weak"))
                    && !(access(self.text()) && self.peek(1) == "fn")
                    && !(self.text() == "extern"
                        && self
                            .token(1)
                            .is_some_and(|token| token.kind == TokenKind::String));
                self.atom(mode, type_item);
                self.reject_shared_path(shared_type);
                self.postfix(mark, mode, write_in_index, type_name, true);
            }
        }
    }

    fn shared_type_tail(&self, mode: Mode) -> bool {
        mode.type_items()
            && match self.peek(1) {
                // A bracket here starts a type argument, except inside the call.
                "[" => matches!(mode, Mode::Index | Mode::Shape),
                "??" => matches!(self.peek(2), "]" | "," | ")" | "|"),
                "]" | "," | ")" | "|" | "?" | "." => true,
                _ => false,
            }
    }

    fn atom(&mut self, mode: Mode, type_item: bool) {
        use NodeKind::*;
        let mark = self.mark();
        let kind = match (self.kind(), self.text()) {
            (Some(TokenKind::BrokenString), _) => {
                self.failed = true;
                Error
            }
            (Some(TokenKind::StringOpen), _) if !mode.is_type() => return self.interpolated(),
            (Some(TokenKind::Word), "True" | "False" | "None")
            | (Some(TokenKind::Number | TokenKind::String), _)
                if !mode.is_type() =>
            {
                Literal
            }
            (_, "?") if mode == Mode::Shape => Literal,
            (_, "(") if mode.is_type() => return self.type_parens(),
            (_, "(") => {
                let items = match mode {
                    Mode::WriteArgument if type_item => Mode::WriteArgument,
                    mode if type_item && mode.type_items() => Mode::Shape,
                    _ => Mode::Value,
                };
                return self.group("(", ")", Paren, items);
            }
            (_, "[") if !mode.is_type() => return self.delimited("[", "]", List),
            (_, "{") if !mode.is_type() => return self.delimited("{", "}", Set),
            (_, "launch") if !mode.is_type() => return self.launch(),
            (_, "fn") if mode.type_items() => return self.callable(),
            (_, "extern")
                if mode.type_items()
                    && self
                        .token(1)
                        .is_some_and(|token| token.kind == TokenKind::String) =>
            {
                return self.callable();
            }
            (_, word) if mode.type_items() && access(word) && self.peek(1) == "fn" => {
                return self.callable();
            }
            (_, "dyn") if mode.type_items() => {
                self.bump();
                if self.kind() != Some(TokenKind::Word)
                    || (reserved(self.text()) && !matches!(self.text(), "shared" | "weak"))
                {
                    self.expected("a type name");
                } else {
                    let name = self.mark();
                    let shared_type = matches!(self.text(), "shared" | "weak");
                    self.bump();
                    self.finish(name, Name);
                    self.reject_shared_path(shared_type);
                    self.postfix(name, Mode::Type, false, true, true);
                }
                self.finish(mark, DynType);
                return;
            }
            (_, "shared" | "weak") if mode.type_items() => Name,
            (Some(TokenKind::Word), word) if !reserved(word) => Name,
            _ => {
                self.expected(if mode.is_type() {
                    "a type"
                } else {
                    "an expression"
                });
                return;
            }
        };
        self.bump();
        self.finish(mark, kind);
    }

    fn reject_shared_path(&mut self, shared_type: bool) {
        if shared_type && self.text() == "." {
            self.expected("the end of the type name");
        }
    }

    fn type_parens(&mut self) {
        let mark = self.mark();
        if let Some((outer, pair)) = self.open_group("(") {
            self.type_expr();
            self.close_group(")", outer, pair);
        }
        self.finish(mark, NodeKind::Paren);
    }

    fn postfix(
        &mut self,
        base: Mark,
        mode: Mode,
        write_in_index: bool,
        type_name: bool,
        suffixes: bool,
    ) {
        let first = self.cursor;
        let mut path = type_name;
        let mut arguments = type_name;
        while !self.failed {
            match self.text() {
                "." | "?." if !mode.is_type() || (self.text() == "." && path) => {
                    let mark = self.mark();
                    self.bump();
                    self.checked_name(!mode.is_type());
                    self.finish(mark, NodeKind::Member);
                }
                "(" if !mode.is_type() => {
                    // The first call on bare `write` can also carry a parenthesized type.
                    let arguments =
                        if write_in_index && self.cursor == first && self.one_unnamed_argument() {
                            Mode::WriteArgument
                        } else {
                            Mode::Value
                        };
                    self.group("(", ")", NodeKind::Arguments, arguments);
                }
                "[" if !mode.is_type() || arguments => {
                    path = false;
                    arguments = false;
                    self.group_items("[", "]", NodeKind::Brackets, Mode::Index, mode.is_type());
                }
                "?" if suffixes => {
                    path = false;
                    arguments = false;
                    self.bump();
                }
                "??" if suffixes
                    && (mode.is_type()
                        || (mode.type_items()
                            && matches!(self.peek(1), "]" | "," | ")" | "|"))) =>
                {
                    path = false;
                    arguments = false;
                    self.bump();
                }
                _ => break,
            }
        }
        if self.cursor != first {
            self.finish(base, NodeKind::Chain);
        }
    }

    fn one_unnamed_argument(&self) -> bool {
        let close = self.closes[self.cursor];
        let mut at = self.after(self.cursor);
        if at >= close {
            return false;
        }
        let text = self.source.text();
        if self
            .token_at(at)
            .is_some_and(|token| token.kind == TokenKind::Word)
            && self
                .token_at(self.after(at))
                .is_some_and(|token| token.text(text) == "=")
        {
            return false;
        }
        // Delimiter pairs let us skip nested groups without scanning their contents twice.
        while at < close {
            if self
                .token_at(at)
                .is_some_and(|token| matches!(token.text(text), "," | "for"))
            {
                return false;
            }
            at = self.after(at.max(self.closes[at]));
        }
        true
    }

    fn infix(&mut self, mark: Mark, minimum: u8, mode: Mode, mut type_item: bool) {
        while let Some((rank, kind)) = self
            .operator(mode, 0)
            .filter(|(rank, _)| !self.failed && *rank >= minimum)
        {
            if mode.is_type() && self.text() == "+" {
                if mode != Mode::TypeBound && !self.allows_bounds(mark) {
                    self.error("M1012", "Expected the end of the type, found +".to_string());
                    break;
                }
                while !self.failed && self.eat("+") {
                    self.bound_path();
                }
                self.finish(mark, NodeKind::Binary);
                continue;
            }
            if kind == NodeKind::Range {
                type_item = false;
                self.range(mark, mode);
                continue;
            }
            loop {
                type_item &= self.text() == "|";
                let right_associative = matches!(rank, POWER | FALLBACK);
                if right_associative && !self.enter_nesting() {
                    break;
                }
                let words = matches!((self.text(), self.peek(1)), ("is", "not") | ("not", "in"));
                self.bump();
                if words {
                    self.bump();
                }
                self.ranked_form(
                    if right_associative { rank } else { rank + 1 },
                    mode,
                    true,
                    type_item,
                );
                if right_associative {
                    self.depth -= 1;
                }
                if self.failed || self.operator(mode, 0) != Some((rank, kind)) {
                    break;
                }
            }
            self.finish(mark, kind);
        }
    }

    fn allows_bounds(&self, mark: Mark) -> bool {
        let mut roots = self.builder.roots_since(mark.roots);
        let Some(root) = roots.next() else {
            return false;
        };
        roots.next().is_none() && (root.kind == NodeKind::DynType || self.grouped_callable(root))
    }

    fn grouped_callable(&self, node: &Pending) -> bool {
        if !matches!(node.kind, NodeKind::Paren | NodeKind::Chain) {
            return false;
        }
        let mut children = self.builder.children(node);
        let Some(child) = children.next() else {
            return false;
        };
        children.next().is_none()
            && (node.kind == NodeKind::Paren && child.kind == NodeKind::FunctionType
                || self.grouped_callable(child))
    }

    fn bound_path(&mut self) {
        if self.kind() != Some(TokenKind::Word) || reserved(self.text()) {
            self.expected("a bound name");
            return;
        }
        let mark = self.mark();
        self.bump();
        self.finish(mark, NodeKind::Name);
        self.postfix(mark, Mode::Type, false, true, false);
    }

    pub(super) fn expression_operator_follows(&self) -> bool {
        self.peek(1) == "if" || self.operator(Mode::Value, 1).is_some()
    }

    fn operator(&self, mode: Mode, offset: usize) -> Option<(u8, NodeKind)> {
        let word = self.peek(offset);
        if mode.is_type() && !matches!(word, "+" | "|") {
            return None;
        }
        let rank = match word {
            "??" => FALLBACK,
            "or" => 2,
            "and" => 3,
            "to" | "to+" => return Some((RANGE, NodeKind::Range)),
            "not" if self.peek(offset + 1) == "in" => return Some((COMPARE, NodeKind::Comparison)),
            "==" | "!=" | "<" | "<=" | ">" | ">=" | "is" | "in" => {
                return Some((COMPARE, NodeKind::Comparison));
            }
            "|" => 7,
            "^" => 8,
            "&" => 9,
            "<<" | ">>" => 10,
            "+" | "-" => 11,
            "*" | "/" | "//" | "%" | "@" => 12,
            "**" => POWER,
            _ => return None,
        };
        Some((rank, NodeKind::Binary))
    }

    fn range(&mut self, mark: Mark, mode: Mode) {
        let operator = self.token(0).unwrap().range();
        let inclusive = self.text() == "to+";
        self.bump();
        let missing = self.eol() || matches!(self.text(), "step" | "]" | ")" | "}" | ",");
        if inclusive && missing {
            let error = Diagnostic::error("M1015", "An inclusive range needs a stop")
                .at(Span::new(self.source, operator));
            self.diagnostics.push(error);
            self.failed = true;
        } else if !missing || mode != Mode::Index {
            if self.text() == "step" {
                self.expected("a stop bound");
            } else {
                self.expression(RANGE + 1);
            }
        }
        if !self.failed && self.text() == "step" {
            let step = self.mark();
            self.bump();
            self.expression(RANGE + 1);
            self.finish(step, NodeKind::Step);
        }
        self.finish(mark, NodeKind::Range);
        if !self.failed && matches!(self.text(), "to" | "to+") {
            self.error("M1018", "Parenthesize consecutive ranges".to_string());
        }
    }

    pub(super) fn open_group(&mut self, open: &str) -> Option<(usize, usize)> {
        if self.text() != open {
            self.expected(&format!("{open:?}"));
            return None;
        }
        if !self.enter_nesting() {
            return None;
        }
        let outer = self.join_until;
        let pair = self.closes[self.cursor];
        self.join_until = outer.max(pair);
        self.bump();
        Some((outer, pair))
    }

    pub(super) fn close_group(&mut self, close: &str, outer: usize, pair: usize) {
        self.depth -= 1;
        if pair == 0 {
            // The delimiter pass already reported the unclosed opener.
            self.failed = true;
            self.join_until = outer;
            return;
        } else if self.cursor < pair {
            let mark = self.mark();
            self.expected(&format!("{close:?}"));
            while self.cursor < pair {
                self.bump();
            }
            self.finish(mark, NodeKind::Error);
        }
        self.join_until = outer;
        if self.cursor == pair {
            if self.text() != close {
                self.expected(&format!("{close:?}"));
            }
            self.bump();
        }
    }

    fn group(&mut self, open: &str, close: &str, kind: NodeKind, mode: Mode) {
        self.group_items(open, close, kind, mode, false);
    }

    fn group_items(
        &mut self,
        open: &str,
        close: &str,
        mut kind: NodeKind,
        mode: Mode,
        require_item: bool,
    ) {
        use NodeKind::*;
        let start = self.mark();
        let Some((outer, pair)) = self.open_group(open) else {
            return;
        };
        let allows_generator = kind != Parameters && mode != Mode::Index;
        let mode = if mode == Mode::PlaceIndex {
            Mode::Index
        } else {
            mode
        };
        let mut comma = false;
        let empty = self.text() == close;
        if empty && require_item {
            self.expected("a type argument");
        }
        while !self.failed && !self.eol() && self.text() != close {
            let before = self.cursor;
            let item = self.mark();
            self.item(kind, mode);
            let generated = if !comma && allows_generator {
                self.generator(item)
            } else {
                false
            };
            if matches!(kind, Set | Dict) {
                if !generated && self.text() == ":" && (kind == Dict || !comma) {
                    self.bump();
                    kind = Dict;
                    let value = self.mark();
                    self.expression(0);
                    let generated = !comma && self.generator(value);
                    self.finish(item, Pair);
                    if generated {
                        break;
                    }
                } else if kind == Dict {
                    self.expected("':'");
                }
            }
            if generated || self.cursor == before || !self.eat(",") {
                break;
            }
            comma = true;
        }
        self.close_group(close, outer, pair);
        if kind == Paren && (comma || empty) {
            kind = Tuple;
        } else if kind == Set && empty {
            kind = Dict;
        }
        self.finish(start, kind);
    }

    fn item(&mut self, kind: NodeKind, mode: Mode) {
        use NodeKind::*;
        let mark = self.mark();
        if mode == Mode::Binder {
            self.binder();
        } else if mode == Mode::CallableParameter {
            if self.text() == "*" {
                self.pack();
            } else if (self.text() == "copy" || (access(self.text()) && self.peek(1) != "fn"))
                && (self.word_follows() || self.peek(1) == "(")
            {
                self.bump();
                self.type_expr();
                self.finish(mark, Parameter);
            } else {
                self.type_expr();
            }
        } else if matches!(kind, Arguments | Brackets)
            && self.kind() == Some(TokenKind::Word)
            && self.peek(1) == "="
        {
            self.name();
            self.bump();
            self.form(0, mode);
            self.finish(mark, Argument);
        } else if mode == Mode::Shape && self.kind() == Some(TokenKind::Word) && self.peek(1) == ":"
        {
            self.name();
            self.bump();
            self.form(0, Mode::Shape);
            self.finish(mark, Dimension);
        } else if mode == Mode::Index && self.text() == "*" {
            self.pack();
        } else if mode == Mode::Index
            && self.text() == "write"
            && self.word_follows()
            && !matches!(self.peek(1), "fn" | "if")
            && self.operator(mode, 1).is_none()
        {
            self.bump();
            self.type_expr();
            self.finish(mark, Parameter);
        } else {
            self.form(
                0,
                if kind == Brackets && mode == Mode::Index {
                    Mode::IndexItem
                } else {
                    mode
                },
            );
        }
    }

    fn generator(&mut self, mark: Mark) -> bool {
        let first = self.cursor;
        while !self.failed
            && (self.text() == "for" || (self.text() == "parallel" && self.peek(1) == "for"))
        {
            let clause = self.mark();
            let parallel = self.eat("parallel");
            self.bump();
            self.pattern();
            if self.require("in") {
                self.expression(FALLBACK);
            }
            if parallel && self.eat("on") {
                self.path_index();
            }
            while !self.failed && self.eat("if") {
                self.expression(FALLBACK);
            }
            self.finish(clause, NodeKind::Clause);
        }
        if self.cursor == first {
            false
        } else {
            self.finish(mark, NodeKind::Generator);
            true
        }
    }

    fn starts_closure(&self) -> bool {
        let mut index = self.cursor;
        let text = |at| {
            self.token_at(at)
                .map_or("", |token| token.text(self.source.text()))
        };
        if text(index) == "async" {
            index = self.after(index);
        }
        if text(index) == "move" {
            index = self.after(index);
        }
        if text(index) == "(" {
            let close = self.closes[index];
            close != 0 && text(self.after(close)) == "=>"
        } else {
            self.token_at(index)
                .is_some_and(|token| token.kind == TokenKind::Word)
                && text(self.after(index)) == "=>"
        }
    }

    fn closure(&mut self, mark: Mark) {
        self.eat("async");
        self.eat("move");
        if self.text() == "(" {
            self.binders();
        } else {
            self.name();
        }
        if self.require("=>") {
            self.expression(0);
        }
        self.finish(mark, NodeKind::Closure);
    }

    pub(super) fn binders(&mut self) {
        self.group("(", ")", NodeKind::Parameters, Mode::Binder);
    }

    fn binder(&mut self) {
        let mark = self.mark();
        if (access(self.text()) || self.text() == "copy")
            && !matches!(self.peek(1), ":" | "," | ")")
        {
            self.bump();
        }
        self.name();
        if self.eat(":") {
            self.type_expr();
        }
        self.finish(mark, NodeKind::Parameter);
    }

    fn callable(&mut self) {
        let mark = self.mark();
        if self.eat("extern") {
            self.abi();
        } else if access(self.text()) {
            self.bump();
        }
        self.require("fn");
        self.group("(", ")", NodeKind::Parameters, Mode::CallableParameter);
        if self.require("->") && self.enter_nesting() {
            self.type_expr();
            self.depth -= 1;
        }
        self.finish(mark, NodeKind::FunctionType);
    }

    pub(super) fn pack(&mut self) {
        let mark = self.mark();
        self.bump();
        let name = self.mark();
        let start = self.cursor;
        self.name();
        if self.cursor != start {
            self.finish(name, NodeKind::Name);
        }
        self.finish(mark, NodeKind::Pack);
    }

    pub(super) fn path(&mut self) {
        let mark = self.mark();
        self.name();
        while !self.failed && self.eat(".") {
            self.name();
        }
        self.finish(mark, NodeKind::Path);
    }

    pub(super) fn path_index(&mut self) {
        let mark = self.mark();
        self.path();
        if !self.failed && self.text() == "[" {
            self.group("[", "]", NodeKind::Brackets, Mode::PlaceIndex);
            self.finish(mark, NodeKind::Chain);
        }
    }

    fn launch(&mut self) {
        let mark = self.mark();
        self.bump();
        self.path();
        self.delimited("(", ")", NodeKind::Arguments);
        if self.require("on") {
            self.path_index();
        }
        if self.require("grid") && self.require("=") {
            let tuple = self.mark();
            if let Some((outer, pair)) = self.open_group("(") {
                for item in 0..3 {
                    self.expression(0);
                    if item < 2 && !self.require(",") {
                        break;
                    }
                }
                self.close_group(")", outer, pair);
            }
            self.finish(tuple, NodeKind::Tuple);
        }
        self.finish(mark, NodeKind::Launch);
    }
}

fn prefix(word: &str) -> bool {
    matches!(
        word,
        "+" | "-" | "~" | "move" | "borrow" | "await" | "spawn" | "comptime" | "shared" | "weak"
    )
}
