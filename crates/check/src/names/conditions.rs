//! Check Boolean conditions and agree on the result type of both conditional arms.

use super::{Body, context::Expected, nodes};
use crate::{scalar::Known, types::ValueType};
use report::{Diagnostic, Span};
use syntax::{Element, Node};

pub(super) fn guard(node: Node<'_>) -> Option<Node<'_>> {
    let mut parts = node
        .children()
        .skip_while(|part| !matches!(part, Element::Token(token) if token.text() == "if"));
    parts.next()?;
    match parts.next()? {
        Element::Node(condition) => Some(condition),
        _ => None,
    }
}

impl Body<'_, '_> {
    pub(super) fn require_bool(&mut self, condition: Node<'_>) -> bool {
        if self.failed.contains(&condition.id()) {
            return false;
        }
        if let Some(ty) = self.expression_type(condition)
            && ty.as_ref() != "bool"
        {
            self.checked.diagnostics.push(
                Diagnostic::error("M2032", format!("Condition requires bool, found {ty}"))
                    .at(Span::new(self.source, condition.range())),
            );
            self.failed.insert(condition.id());
            return false;
        }
        true
    }

    pub(super) fn conditional_type(
        &mut self,
        node: Node<'_>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let mut parts = nodes(node);
        let (first, test, last) = (parts.next()?, parts.next()?, parts.next()?);
        if !self.require_bool(test)
            || [first, last]
                .iter()
                .any(|arm| self.failed.contains(&arm.id()))
        {
            return None;
        }
        let expected = expected.map_or("", |expected| expected.ty.as_ref());
        if self.never(first) {
            return self.type_for_contract(last, expected);
        }
        if self.never(last) {
            return self.type_for_contract(first, expected);
        }
        let a = self.type_for_contract(first, expected)?;
        let b = self.type_for_contract(last, expected)?;
        if a != b {
            self.checked.diagnostics.push(
                Diagnostic::error(
                    "M2033",
                    format!("Conditional expression has arms of type {a} and {b}"),
                )
                .at(Span::new(self.source, last.range()))
                .with_related(
                    format!("First arm has type {a}"),
                    Span::new(self.source, first.range()),
                ),
            );
            return None;
        }
        if let Some(choice) = self.known_value(test).and_then(Known::boolean) {
            self.remember_value(node, self.known_value(if choice { first } else { last }));
        }
        Some(a)
    }
}
