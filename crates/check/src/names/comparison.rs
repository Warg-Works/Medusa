//! Check chained comparisons and remember the single evaluation of each operand.

use super::{
    Body,
    arithmetic::{arithmetic_input, common_type, numeric},
    calls::top_level,
    indexing::dictionary,
    members::sequence_element,
};
use crate::{inference::Pending, numbers::integer_type, scalar::Known};
use report::{Diagnostic, Span};
use syntax::{Element, Node, NodeKind, Token};

/// The token range also covers the second word in `not in` and `is not`.
#[derive(Clone, Copy)]
struct Operator<'a> {
    first: Token<'a>,
    end: u32,
}

/// The item to compare, or why this checker cannot read the container.
enum Membership<'a> {
    Item(&'a str),
    Later(&'static str),
    NotContainer,
}

/// Comparison state shared by the type walk and its short-circuit decisions.
pub(super) struct Comparison<'a> {
    operators: Vec<Operator<'a>>,
    prior: Option<Node<'a>>,
    next: usize,
    all_true: bool,
    any_false: bool,
    waiting: Vec<Pending>,
}

impl<'a> Comparison<'a> {
    pub(super) fn new(node: Node<'a>) -> Self {
        let mut operators = Vec::new();
        let mut operator: Option<Operator<'_>> = None;
        for part in node.children() {
            match part {
                Element::Token(token) => {
                    let end = token.range().end;
                    operator.get_or_insert(Operator { first: token, end }).end = end;
                }
                Element::Node(_) => operators.extend(operator.take()),
            }
        }
        Self {
            operators,
            prior: None,
            next: 0,
            all_true: true,
            any_false: false,
            waiting: Vec::new(),
        }
    }

    pub(super) fn operand(
        &mut self,
        body: &mut Body<'a, '_>,
        expression: Node<'a>,
        node: Node<'a>,
    ) {
        if let Some(prior) = self.prior.replace(node)
            && let Some(&operator) = self.operators.get(self.next)
        {
            self.next += 1;
            let (compatible, pending) =
                body.check_comparison_pair(expression, operator, prior, node);
            self.waiting.extend(pending);
            let truth = if compatible && !self.any_false {
                body.known_value(prior)
                    .zip(body.known_value(node))
                    .and_then(|(a, b)| a.compare(b, operator.first.text()))
            } else {
                None
            };
            self.all_true &= truth == Some(true);
            self.any_false |= truth == Some(false);
        }
    }

    pub(super) fn has_pair(&self) -> bool {
        self.next > 0
    }

    pub(super) fn result(&self) -> Option<Known> {
        if self.any_false {
            Some(Known::Bool(false))
        } else if self.next > 0 && self.all_true {
            Some(Known::Bool(true))
        } else {
            None
        }
    }

    pub(super) fn postpone_result(&mut self, body: &mut Body<'a, '_>, expression: Node<'a>) {
        if self.waiting.is_empty() {
            return;
        }
        let pending = body.defer(std::mem::take(&mut self.waiting), move |body| {
            if body.later_module(expression).is_some() {
                return None;
            }
            body.evaluate(expression, "bool".into());
            Some("bool".into())
        });
        body.remember_pending(expression, pending);
    }
}

impl<'a> Body<'a, '_> {
    fn check_comparison_pair(
        &mut self,
        expression: Node<'a>,
        operator: Operator<'a>,
        left: Node<'a>,
        right: Node<'a>,
    ) -> (bool, Option<Pending>) {
        let membership = matches!(operator.first.text(), "in" | "not");
        let inputs: Vec<_> = [left, right]
            .into_iter()
            .filter_map(|node| self.open_type(node))
            .collect();
        if inputs.is_empty() {
            if membership {
                self.check_membership(expression, operator, left, right);
                return (false, None);
            }
            return (self.comparison_pair(operator.first, left, right), None);
        }
        self.literals.hold(left);
        self.literals.hold(right);
        let pending = self.defer(inputs, move |body| {
            if membership {
                body.check_membership(expression, operator, left, right)?;
                Some("bool".into())
            } else {
                body.comparison_pair(operator.first, left, right);
                None
            }
        });
        (false, membership.then_some(pending))
    }

    fn check_membership(
        &mut self,
        expression: Node<'a>,
        operator: Operator<'a>,
        left: Node<'a>,
        right: Node<'a>,
    ) -> Option<()> {
        if self.failed.contains(&left.id()) || self.failed.contains(&right.id()) {
            return None;
        }
        if let Some(module) = self.later_module(right).or_else(|| self.later_module(left)) {
            self.leave_to(expression, module);
            return None;
        }
        if right.kind() == NodeKind::Range {
            self.leave_to(expression, "M11");
            return None;
        }
        let container = self.expression_type(right)?;
        let actual = match self.membership(&container) {
            Membership::Later(module) => {
                self.leave_to(expression, module);
                return None;
            }
            Membership::Item(item) => {
                let actual = self.type_with_peer(left, item, true)?;
                if actual.as_ref() == item
                    || (integer_type(&actual).is_some() && integer_type(item).is_some())
                    || (numeric(&actual)
                        && numeric(item)
                        && common_type(arithmetic_input(&actual), arithmetic_input(item)).is_some())
                {
                    return Some(());
                }
                actual
            }
            Membership::NotContainer => self.expression_type(left)?,
        };
        let name = if operator.first.text() == "not" {
            "not in"
        } else {
            "in"
        };
        self.checked.diagnostics.push(
            Diagnostic::error(
                "M2014",
                format!("{name} requires an element and a compatible container, found {actual} and {container}"),
            )
            .at(Span::new(self.source, operator.first.range().start..operator.end)),
        );
        None
    }

    fn membership<'t>(&self, ty: &'t str) -> Membership<'t> {
        let mut inner = ty;
        let mut optional = false;
        loop {
            let answer = if top_level(inner, '|').nth(1).is_some() {
                Membership::Later("M6")
            } else if let Some(base) = inner
                .strip_suffix('?')
                .or_else(|| inner.strip_prefix("option[")?.strip_suffix(']'))
            {
                inner = base;
                optional = true;
                continue;
            } else if let Some(item) = sequence_element(inner)
                .or_else(|| dictionary(inner).map(|(key, _)| key))
                .or_else(|| inner.strip_prefix("set[")?.strip_suffix(']'))
                .or((inner == "bytes").then_some("u8"))
            {
                Membership::Item(item)
            } else if inner == "str" {
                Membership::Later("M8")
            } else if matches!(inner.split('[').next(), Some("tensor" | "vec" | "matrix")) {
                Membership::Later("M12")
            } else if self
                .local(inner)
                .is_some_and(|binding| binding.later == Some("M7"))
            {
                Membership::Later("M7")
            } else if let Some(module) = self.headers.get(inner).and_then(|header| header.later) {
                Membership::Later(module)
            } else {
                Membership::NotContainer
            };
            return if optional && !matches!(answer, Membership::NotContainer) {
                Membership::Later("M6")
            } else {
                answer
            };
        }
    }

    fn comparison_pair(&mut self, operator: Token<'a>, left: Node<'a>, right: Node<'a>) -> bool {
        let op = operator.text();
        if !matches!(op, "<" | "<=" | ">" | ">=" | "==" | "!=")
            || self.failed.contains(&left.id())
            || self.failed.contains(&right.id())
        {
            return false;
        }
        let Some(peer) = self.peer_type([left, right]) else {
            return false;
        };
        let (Some(a), Some(b)) = (
            self.type_with_peer(left, &peer, true),
            self.type_with_peer(right, &peer, true),
        ) else {
            return false;
        };
        if integer_type(&a).is_some() && integer_type(&b).is_some() {
            return true;
        }
        if numeric(&a) && numeric(&b) {
            if common_type(arithmetic_input(&a), arithmetic_input(&b)).is_some() {
                return true;
            }
            self.promotion_error("Comparing", operator, Some(left), right, &a, &b);
        } else if a.as_ref() == "bool" || b.as_ref() == "bool" {
            if a == b && matches!(op, "==" | "!=") {
                return true;
            }
            self.operator_type_error(
                operator,
                "compatible operands (bool supports only == and !=)",
                &a,
                &b,
            );
        } else if numeric(&a) != numeric(&b) {
            self.operator_type_error(operator, "compatible numeric operands", &a, &b);
        } else if a.as_ref() == "char" || b.as_ref() == "char" {
            if a == b {
                return true;
            }
            self.operator_type_error(operator, "two char operands", &a, &b);
        }
        false
    }
}
