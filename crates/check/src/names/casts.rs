//! Recognize scalar conversions and distinguish known failure from a runtime check.

use super::{Body, file_function, nodes, words};
use crate::{
    conversion::{Mode, literal_cast, needs_mode, value_cast},
    numbers::{float_max, integer_type},
    types::ValueType,
};
use report::{Diagnostic, Span};
use syntax::{Node, NodeKind};

/// A direct conversion call, without an extra postfix operation.
pub(crate) struct CastSite<'a> {
    pub(crate) callee: Node<'a>,
    pub(crate) arguments: Node<'a>,
    exact: bool,
}

pub(crate) fn cast_site(node: Node<'_>) -> Option<CastSite<'_>> {
    let mut parts = nodes(node);
    let callee = parts.next().filter(|node| node.kind() == NodeKind::Name)?;
    let next = parts.next()?;
    let exact = next.kind() == NodeKind::Member
        && words(next)
            .next()
            .is_some_and(|word| word.text() == "try_from");
    let arguments = if exact { parts.next()? } else { next };
    (arguments.kind() == NodeKind::Arguments && parts.next().is_none()).then_some(CastSite {
        callee,
        arguments,
        exact,
    })
}

impl<'a> Body<'a, '_> {
    pub(super) fn visible_cast(&self, node: Node<'a>) -> Option<(CastSite<'a>, ValueType)> {
        if node.kind() != NodeKind::Chain {
            return None;
        }
        let site = cast_site(node)?;
        let name = site.callee.text();
        if self.local(name).is_some() || file_function(self.headers, name) {
            return None;
        }
        let ty = self.types.cast_target(name)?;
        Some((site, ty))
    }

    pub(super) fn check_conversion(
        &mut self,
        node: Node<'a>,
        site: CastSite<'a>,
        to: ValueType,
        reachable: bool,
    ) -> Option<ValueType> {
        let mut supplied = nodes(site.arguments);
        let argument = match supplied.next() {
            Some(argument) if argument.kind() != NodeKind::Argument => argument,
            _ => return self.cast_error(site.callee, format!("Conversion to {to} needs a value")),
        };
        self.literals.for_conversion(argument);
        if self.failed.contains(&argument.id()) {
            return None;
        }
        let mode = if let Some(option) = supplied.next() {
            let mode = words(option)
                .next()
                .filter(|label| label.text() == "mode")
                .and_then(|_| nodes(option).next())
                .filter(|name| name.kind() == NodeKind::Name)
                .and_then(|name| Mode::named(name.text()));
            let Some(mode) = mode.filter(|_| {
                !site.exact && option.kind() == NodeKind::Argument && supplied.next().is_none()
            }) else {
                return self.cast_error(site.callee, format!("Invalid conversion mode for {to}"));
            };
            mode
        } else {
            Mode::Plain
        };
        let from = self.expression_type(argument)?;
        if self.types.crosses_distinct_types(&from, &to) {
            self.checked.diagnostics.push(
                Diagnostic::error("M2013", format!("Cannot convert {from} directly to {to}"))
                    .at(Span::new(self.source, site.callee.range()))
                    .with_help("Convert through the base type first."),
            );
            return None;
        }
        if site.exact {
            return Some(format!("result[{to}, ConversionError]").into());
        }
        let to_integer = integer_type(&to).is_some();
        let to_float = float_max(&to).is_some();
        if (mode == Mode::Wrap && (!to_integer || integer_type(&from).is_none()))
            || (matches!(mode, Mode::Floor | Mode::Ceil | Mode::Truncate) && !to_integer)
            || (mode != Mode::Plain && !to_integer && !to_float)
        {
            return self.cast_error(
                site.callee,
                format!("Conversion mode cannot convert {from} to {to}"),
            );
        }
        let literal = self.literals.number(argument);
        let value = self.known_value(argument);
        if mode == Mode::Plain && needs_mode(literal, value, &from, &to) {
            return self.cast_error(
                site.callee,
                format!("Conversion from {from} to {to} requires a rounding mode"),
            );
        }
        if (to_integer || to_float)
            && (integer_type(&from).is_some() || float_max(&from).is_some())
            && (literal.is_some() || value.is_some())
        {
            let converted = if let Some(literal) = literal {
                literal_cast(literal, mode, &to)
            } else {
                value.and_then(|value| value_cast(value, mode, &to))
            };
            if reachable && converted.is_none() {
                return self.cast_error(
                    site.callee,
                    format!("Value is not representable in {to} under this conversion from {from}"),
                );
            }
            self.remember_value(node, converted);
        } else if reachable && (to_integer || to_float) && from != to {
            self.checked
                .guarded_operations
                .record(site.callee.range(), to.clone());
        }
        self.conversions.insert(node.id());
        Some(to)
    }

    fn cast_error(&mut self, callee: Node<'_>, message: String) -> Option<ValueType> {
        self.checked
            .diagnostics
            .push(Diagnostic::error("M2013", message).at(Span::new(self.source, callee.range())));
        None
    }
}
