//! Check division and remainder at the selected scalar width.

use super::{Body, arithmetic::common_type, nodes, tokens};
use crate::{
    numbers::integer_type,
    scalar::{Integer, Known},
    types::ValueType,
};
use report::{Diagnostic, Span};
use syntax::{Node, NodeKind, Token};

impl<'a> Body<'a, '_> {
    pub(super) fn division_type_error(
        &mut self,
        operator: Token<'_>,
        expected: &str,
        a: &str,
        b: &str,
    ) {
        self.checked.diagnostics.push(
            Diagnostic::error(
                "M2014",
                format!("{} requires {expected}, found {a} and {b}", operator.text()),
            )
            .at(Span::new(self.source, operator.range())),
        );
    }

    pub(super) fn named_division(&mut self, node: Node<'a>, reachable: bool) -> Option<ValueType> {
        let mut parts = nodes(node);
        let callee = parts.next().filter(|part| part.kind() == NodeKind::Name)?;
        let name = callee.text();
        if !matches!(name, "trunc_div" | "rem")
            || self.local(name).is_some()
            || self.headers.contains_key(name)
        {
            return None;
        }
        let operator = tokens(callee).next()?;
        let args = parts
            .next()
            .filter(|part| part.kind() == NodeKind::Arguments)?;
        if parts.next().is_some() || self.failed.contains(&args.id()) {
            return None;
        }
        let mut args = nodes(args);
        let (a, b) = (args.next()?, args.next()?);
        if args.next().is_some() {
            return None;
        }
        let (a_ty, b_ty) = self.numeric_call_types(a, b)?;
        if integer_type(&a_ty).is_none() || integer_type(&b_ty).is_none() {
            self.division_type_error(operator, "integer operands", &a_ty, &b_ty);
            return None;
        }
        let Some(ty) = common_type(&a_ty, &b_ty) else {
            self.checked.diagnostics.push(
                Diagnostic::error(
                    "M2011",
                    format!("{name} needs a common type for {a_ty} and {b_ty}"),
                )
                .at(Span::new(self.source, operator.range())),
            );
            return None;
        };
        let known = self.integer_division(
            self.known_value(a),
            self.known_value(b),
            ty,
            operator,
            reachable,
        );
        self.remember_value(node, known);
        Some(ty.into())
    }

    pub(super) fn integer_division(
        &mut self,
        a: Option<Known>,
        b: Option<Known>,
        ty: &str,
        operator: Token<'_>,
        reachable: bool,
    ) -> Option<Known> {
        let (signed, width) = integer_type(ty)?;
        if let Some(Known::Integer(b)) = b
            && b.magnitude == 0
        {
            if reachable {
                self.checked.diagnostics.push(
                    Diagnostic::error(
                        "M2015",
                        format!("{} cannot use a divisor of 0", operator.text()),
                    )
                    .at(Span::new(self.source, operator.range())),
                );
            }
            return None;
        }
        let (Some(Known::Integer(a)), Some(Known::Integer(b))) = (a, b) else {
            if reachable {
                self.checked
                    .guarded_operations
                    .record(operator.range(), ty.into());
            }
            return None;
        };
        let floor = matches!(operator.text(), "//" | "%");
        let remainder = matches!(operator.text(), "%" | "rem");
        let result = a.divide(b, floor, remainder);
        let max = Integer::max(signed, width);
        if result > max {
            if reachable {
                self.checked.diagnostics.push(
                    Diagnostic::error(
                        "M2012",
                        format!(
                            "{a} {} {b} exceeds the {ty} maximum of {max}",
                            operator.text()
                        ),
                    )
                    .at(Span::new(self.source, operator.range())),
                );
            }
            None
        } else {
            Some(Known::Integer(result))
        }
    }
}
