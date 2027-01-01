//! Check division and remainder at the selected scalar width.

use super::{Body, arithmetic::common_type, nodes, tokens};
use crate::{
    scalar::{Integer, Known},
    states::{Failure, Stop, TypeState},
    types::{ValueType, builtin_name, integer_layout as integer_type},
};
use report::{Diagnostic, Span};
use syntax::{Node, NodeKind, Token};

impl<'a> Body<'a, '_> {
    pub(super) fn value_operator_type_error(
        &mut self,
        operator: Token<'a>,
        expected: &'static str,
        a: (Node<'a>, ValueType),
        b: (Node<'a>, ValueType),
    ) -> Failure {
        self.failure_message(
            operator.range(),
            [self.message_type(a.0, a.1), self.message_type(b.0, b.1)],
            move |body, [a, b]| {
                body.operator_type_error(operator, expected, &a, &b);
            },
        )
    }

    pub(super) fn operator_type_error(
        &mut self,
        operator: Token<'_>,
        expected: &str,
        a: &ValueType,
        b: &ValueType,
    ) -> Failure {
        self.report_error(
            Diagnostic::error(
                "M2014",
                format!(
                    "{} requires {expected}, found {} and {}",
                    operator.text(),
                    self.types.display(a),
                    self.types.display(b)
                ),
            )
            .at(Span::new(self.source, operator.range())),
        )
    }

    pub(super) fn named_division(&mut self, node: Node<'a>, reachable: bool) -> Option<ValueType> {
        let mut parts = nodes(node);
        let callee = parts.next().filter(|part| part.kind() == NodeKind::Name)?;
        let name = callee.text();
        if !matches!(name, "ceil_div" | "trunc_div" | "rem") {
            return None;
        }
        let operator = tokens(callee).next()?;
        let args = parts
            .next()
            .filter(|part| part.kind() == NodeKind::Arguments)?;
        if self.has_failure(args) {
            return None;
        }
        let mut args = nodes(args);
        let (a, b) = (args.next()?, args.next()?);
        if args.next().is_some() {
            return None;
        }
        let (a_ty, b_ty) = self.numeric_call_types(a, b)?;
        if integer_type(&a_ty).is_none() || integer_type(&b_ty).is_none() {
            let cause = self.operator_type_error(operator, "integer operands", &a_ty, &b_ty);
            self.mark_failed(node, cause);
            return None;
        }
        let Some(ty) = common_type(&a_ty, &b_ty) else {
            self.reject(
                node,
                Diagnostic::error(
                    "M2011",
                    format!(
                        "{name} needs a common type for {} and {}",
                        self.types.display(&a_ty),
                        self.types.display(&b_ty)
                    ),
                )
                .at(Span::new(self.source, operator.range())),
            );
            return None;
        };
        let known = self.integer_division(
            self.known_value(a),
            self.known_value(b),
            &ty,
            operator,
            reachable,
        );
        let known = match known {
            Ok(known) => known,
            Err(stop) => {
                self.states.set(node, TypeState::checked(Err(stop)));
                return None;
            }
        };
        if parts.next().is_none() {
            self.remember_value(node, known);
        }
        Some(ty)
    }

    pub(super) fn integer_division(
        &mut self,
        a: Option<Known>,
        b: Option<Known>,
        ty: &ValueType,
        operator: Token<'_>,
        reachable: bool,
    ) -> Result<Option<Known>, Stop> {
        let Some((signed, width)) = integer_type(ty) else {
            return Ok(None);
        };
        if let Some(Known::Integer(b)) = b
            && b.magnitude == 0
        {
            if reachable {
                let cause = self.report_error(
                    Diagnostic::error(
                        "M2015",
                        format!("{} cannot use a divisor of 0", operator.text()),
                    )
                    .at(Span::new(self.source, operator.range())),
                );
                return Err(Stop::Failed(cause));
            }
            return Ok(None);
        }
        let (Some(Known::Integer(a)), Some(Known::Integer(b))) = (a, b) else {
            if reachable {
                self.guard_operation(operator.range(), *ty);
            }
            return Ok(None);
        };
        let op = operator.text().trim_end_matches('=');
        let floor = matches!(op, "//" | "%");
        let remainder = matches!(op, "%" | "rem");
        let mut result = a.divide(b, floor, remainder);
        if op == "ceil_div" && a.negative == b.negative && !a.magnitude.is_multiple_of(b.magnitude)
        {
            let Some(next) = result.magnitude.checked_add(1) else {
                return Ok(None);
            };
            result = Integer::new(next, false);
        }
        let max = Integer::max(signed, width);
        if result > max {
            if reachable {
                let cause = self.report_error(
                    Diagnostic::error(
                        "M2012",
                        format!(
                            "{a} {} {b} exceeds the {} maximum of {max}",
                            operator.text(),
                            builtin_name(ty)
                        ),
                    )
                    .at(Span::new(self.source, operator.range())),
                );
                return Err(Stop::Failed(cause));
            }
            Ok(None)
        } else {
            Ok(Some(Known::Integer(result)))
        }
    }
}
