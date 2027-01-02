//! Check chained comparisons and remember the single evaluation of each operand.

use super::{
    Body,
    arithmetic::{arithmetic_input, common_type, numeric},
    indexing::dictionary,
    members::sequence_element,
    rules::Rule,
};
use crate::states::TypeState;
use crate::{
    inference::Pending,
    scalar::Known,
    types::{TypeNames, ValueType, integer_layout as integer_type},
};
use report::{Diagnostic, Span};
use syntax::{Element, Node, Token};

/// The token range also covers the second word in `not in` and `is not`.
#[derive(Clone, Copy)]
struct Operator<'a> {
    first: Token<'a>,
    end: u32,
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
            body.run_value_check(expression, |_| Some(ValueType::BOOL))
        });
        body.remember_pending(expression, pending);
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn ordering_rule(&self, op: &str, a: &ValueType, b: &ValueType) -> Rule {
        self.operator_rule(op, a, Some(b), |a, b| {
            let b = b.expect("ordering has two operands");
            (numeric(a) && numeric(b)) || (a == b && matches!(*a, ValueType::STR | ValueType::CHAR))
        })
    }

    fn check_comparison_pair(
        &mut self,
        expression: Node<'a>,
        operator: Operator<'a>,
        left: Node<'a>,
        right: Node<'a>,
    ) -> (bool, Option<Pending>) {
        if self.has_failure(left) || self.has_failure(right) {
            return (false, None);
        }
        let membership = matches!(operator.first.text(), "in" | "not");
        if matches!(operator.first.text(), "==" | "!=") {
            match (self.type_state(left), self.type_state(right)) {
                (a @ TypeState::Open(_), b @ TypeState::Open(_)) => {
                    self.agree_value_parts(a, b, right.range());
                }
                (TypeState::Known(ty), TypeState::Open(_)) => {
                    self.apply_value_evidence(
                        right,
                        &ty,
                        Some(left.range()),
                        super::context::ExpectedFrom::Peer,
                    );
                }
                (TypeState::Open(_), TypeState::Known(ty)) => {
                    self.apply_value_evidence(
                        left,
                        &ty,
                        Some(right.range()),
                        super::context::ExpectedFrom::Peer,
                    );
                }
                _ => {}
            }
        }
        if !membership && self.reject_list_comparison(expression, operator.first, left, right) {
            return (false, None);
        }
        if membership
            && [left, right]
                .into_iter()
                .any(|value| self.open_list_shape(value).is_some())
        {
            self.check_membership(expression, operator, left, right);
            if self.has_failure(expression) {
                return (false, None);
            }
        }
        let inputs = self.open_inputs([left, right]);
        if inputs.is_empty() {
            if membership {
                self.check_membership(expression, operator, left, right);
                return (false, None);
            }
            return (
                self.comparison_pair(expression, operator.first, left, right),
                None,
            );
        }
        self.literals.hold(left);
        self.literals.hold(right);
        let pending = self.defer(inputs, move |body| {
            body.run_value_check(expression, |body| {
                if membership {
                    body.check_membership(expression, operator, left, right)?;
                } else {
                    body.comparison_pair(expression, operator.first, left, right);
                }
                Some(ValueType::BOOL)
            })
        });
        (false, Some(pending))
    }

    fn reject_list_comparison(
        &mut self,
        expression: Node<'a>,
        operator: Token<'a>,
        left: Node<'a>,
        right: Node<'a>,
    ) -> bool {
        let values = [left, right];
        if values
            .iter()
            .all(|&value| self.open_list_shape(value).is_none())
        {
            return false;
        }
        let [Some(a), Some(b)] = values.map(|value| self.known_or_list_shape(value)) else {
            return false;
        };
        let op = operator.text();
        let incompatible = match op {
            "<" | ">" | "<=" | ">=" => self.ordering_rule(op, &a, &b) == Rule::Refused,
            "==" | "!=" => {
                self.operator_rule(op, &a, Some(&b), |a, b| {
                    let b = b.expect("comparison operand");
                    (numeric(a) && numeric(b)) || self.types.same(*a, *b)
                }) == Rule::Refused
                    && [a, b]
                        .iter()
                        .any(|ty| numeric(ty) || matches!(*ty, ValueType::BOOL | ValueType::CHAR))
            }
            _ => false,
        };
        if !incompatible {
            return false;
        }
        let expected =
            if self.type_view(&a).wrapper.is_some() || self.type_view(&b).wrapper.is_some() {
                "compatible comparable operands"
            } else if a == ValueType::BOOL || b == ValueType::BOOL {
                "compatible operands (bool supports only == and !=)"
            } else if numeric(&a) || numeric(&b) {
                "compatible numeric operands"
            } else if a == ValueType::CHAR || b == ValueType::CHAR {
                "two char operands"
            } else if !matches!(op, "==" | "!=") {
                "compatible ordered operands"
            } else {
                // Element types might still make equality possible.
                return false;
            };
        self.report_list_operands(values);
        let cause = self.value_operator_type_error(operator, expected, (left, a), (right, b));
        self.mark_failed(expression, cause);
        true
    }

    fn check_membership(
        &mut self,
        expression: Node<'a>,
        operator: Operator<'a>,
        left: Node<'a>,
        right: Node<'a>,
    ) -> Option<()> {
        if self.has_failure(left) || self.has_failure(right) {
            return None;
        }
        if let TypeState::Later(module) = self.first_later([right, left]) {
            self.leave_to(expression, module);
            self.hold_peer_literals([left, right], module);
            return None;
        }
        let container = self.known_or_list_shape(right)?;
        let actual = match self.type_rule(&container, true, |base| {
            *base == ValueType::STR || membership_item(self.types, base).is_some()
        }) {
            Rule::Later(module) => {
                self.leave_to(expression, module);
                return None;
            }
            Rule::Local if container == ValueType::STR => {
                self.leave_to(expression, "M8");
                return None;
            }
            Rule::Local => {
                let item = membership_item(self.types, &container).expect("known membership type");
                let actual = if let Some((_, shape)) = self.open_list_shape(left) {
                    shape
                } else {
                    self.type_with_peer(left, &item, true)?
                };
                if self.types.same(actual, item)
                    || ((self.types.has_open_part(actual) || self.types.has_open_part(item))
                        && self.types.parts_can_match(actual, item))
                    || (integer_type(&actual).is_some() && integer_type(&item).is_some())
                    || (numeric(&actual)
                        && numeric(&item)
                        && common_type(&arithmetic_input(&actual), &arithmetic_input(&item))
                            .is_some())
                {
                    return Some(());
                }
                actual
            }
            Rule::Refused => self.known_or_list_shape(left)?,
        };
        self.report_list_operands([left, right]);
        let name = if operator.first.text() == "not" {
            "not in"
        } else {
            "in"
        };
        let place = operator.first.range().start..operator.end;
        self.value_error(
            expression,
            [
                self.message_type(left, actual),
                self.message_type(right, container),
            ],
            move |body, [actual, container]| {
                Diagnostic::error(
                    "M2014",
                    format!(
                        "{name} requires an element and a compatible container, found {} and {}",
                        body.types.display(&actual),
                        body.types.display(&container)
                    ),
                )
                .at(Span::new(body.source, place))
            },
        );
        None
    }

    fn comparison_pair(
        &mut self,
        expression: Node<'a>,
        operator: Token<'a>,
        left: Node<'a>,
        right: Node<'a>,
    ) -> bool {
        let op = operator.text();
        if self.has_failure(left) || self.has_failure(right) {
            return false;
        }
        if let TypeState::Later(module) = self.first_later([left, right]) {
            self.leave_to(expression, module);
            self.hold_peer_literals([left, right], module);
            return false;
        }
        let identity = op == "is";
        let equality = matches!(op, "==" | "!=");
        let [a, b] = [left, right].map(|side| match self.type_state(side) {
            TypeState::Known(ty) => Some(ty),
            _ => None,
        });
        // `None` can be an operand of an absence test before it has a value type.
        if identity
            && [a.as_ref(), b.as_ref()]
                .into_iter()
                .flatten()
                .any(|ty| self.types.is_option(ty))
        {
            self.leave_to(expression, "M6");
            return false;
        }
        let (Some(a), Some(b)) = (a, b) else {
            return false;
        };
        if equality && self.different_applications(&a, &b) {
            self.leave_to(expression, "M7");
            return false;
        }
        let ordering = !equality && !identity;
        let rule = if ordering {
            self.ordering_rule(op, &a, &b)
        } else {
            self.operator_rule(op, &a, Some(&b), |a, b| {
                let b = b.expect("comparison operand");
                identity || (numeric(a) && numeric(b)) || self.types.same(*a, *b)
            })
        };
        match rule {
            Rule::Later(module) => {
                self.leave_to(expression, module);
                self.hold_peer_literals([left, right], module);
                return false;
            }
            Rule::Refused
                if !identity
                    && (self.type_view(&a).wrapper.is_some()
                        || self.type_view(&b).wrapper.is_some()) =>
            {
                let cause =
                    self.operator_type_error(operator, "compatible comparable operands", &a, &b);
                self.mark_failed(expression, cause);
                return false;
            }
            _ => {}
        }
        if identity {
            return false;
        }
        if equality
            && !self.types.same(a, b)
            && self.types.list_element(&a).is_some()
            && self.types.list_element(&b).is_some()
        {
            let cause = self.operator_type_error(operator, "lists of the same type", &a, &b);
            self.mark_failed(expression, cause);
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
        let cause = if numeric(&a) && numeric(&b) {
            if common_type(&arithmetic_input(&a), &arithmetic_input(&b)).is_some() {
                return true;
            }
            self.promotion_error("Comparing", operator, Some(left), right, &a, &b)
        } else if a == ValueType::BOOL || b == ValueType::BOOL {
            if a == b && matches!(op, "==" | "!=") {
                return true;
            }
            self.operator_type_error(
                operator,
                "compatible operands (bool supports only == and !=)",
                &a,
                &b,
            )
        } else if numeric(&a) != numeric(&b) {
            self.operator_type_error(operator, "compatible numeric operands", &a, &b)
        } else if a == ValueType::CHAR || b == ValueType::CHAR {
            if a == b {
                return true;
            }
            self.operator_type_error(operator, "two char operands", &a, &b)
        } else if ordering {
            if self.ordering_rule(op, &a, &b) == Rule::Local {
                return true;
            }
            self.operator_type_error(operator, "compatible ordered operands", &a, &b)
        } else {
            return false;
        };
        self.mark_failed(expression, cause);
        false
    }
}

fn membership_item(types: &TypeNames<'_>, ty: &ValueType) -> Option<ValueType> {
    sequence_element(types, ty)
        .or_else(|| dictionary(types, ty).map(|(key, _)| key))
        .or_else(|| types.applied_part(ty, "set", 0))
        .or_else(|| (*ty == ValueType::BYTES).then_some(ValueType::U8))
}
