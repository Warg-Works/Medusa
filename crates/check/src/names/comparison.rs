//! Check chained comparisons and remember the single evaluation of each operand.

use super::{
    Body,
    arithmetic::{arithmetic_input, common_type, numeric},
};
use crate::{numbers::integer_type, scalar::Known};
use syntax::{Element, Node, Token};

/// Comparison state shared by the type walk and its short-circuit decisions.
pub(super) struct Comparison<'a> {
    operators: Vec<Token<'a>>,
    prior: Option<Node<'a>>,
    next: usize,
    all_true: bool,
    any_false: bool,
}

impl<'a> Comparison<'a> {
    pub(super) fn new(node: Node<'a>) -> Self {
        let mut operators = Vec::new();
        let mut operator = None;
        for part in node.children() {
            match part {
                Element::Token(token) => {
                    operator.get_or_insert(token);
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
        }
    }

    pub(super) fn operand(&mut self, body: &mut Body<'a, '_>, node: Node<'a>) {
        if let Some(prior) = self.prior.replace(node)
            && let Some(&operator) = self.operators.get(self.next)
        {
            self.next += 1;
            let compatible = body.check_comparison_pair(operator, prior, node);
            let truth = if compatible && !self.any_false {
                body.known_value(prior)
                    .zip(body.known_value(node))
                    .and_then(|(a, b)| a.compare(b, operator.text()))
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
}

impl<'a> Body<'a, '_> {
    fn check_comparison_pair(
        &mut self,
        operator: Token<'a>,
        left: Node<'a>,
        right: Node<'a>,
    ) -> bool {
        let inputs: Vec<_> = [left, right]
            .into_iter()
            .filter_map(|node| self.open_type(node))
            .collect();
        if inputs.is_empty() {
            return self.comparison_pair(operator, left, right);
        }
        self.literals.hold(left);
        self.literals.hold(right);
        self.defer(inputs, move |body| {
            body.comparison_pair(operator, left, right);
            None
        });
        false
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
