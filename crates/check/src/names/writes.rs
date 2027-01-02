//! Find writes to a constant through a binding, field or index.

use super::{
    Body,
    context::{Direct, Expected, assignment, compound},
    deferred::MessageType,
    flow::{OperationKind, OperationType},
    nodes, words,
};
use crate::{
    inference::Pending,
    scalar::Known,
    states::{Failure, Site, Stop, TypeState},
    types::ValueType,
};
use report::{Diagnostic, Span};
use std::ops::Range;
use syntax::{Element, Node, NodeKind, Token};

/// The source use and declaration of a constant reached through a place.
#[derive(Clone, Copy)]
pub(super) struct ConstantPlace<'a> {
    base: Token<'a>,
    origin: Token<'a>,
    pub(super) pending: Option<Pending>,
}

/// The spelling of a replacement value, used only when the help is short.
pub(super) struct ConstantUpdate<'a> {
    operator: Token<'a>,
    value: Node<'a>,
}

impl ConstantUpdate<'_> {
    fn advice(self, name: &str) -> Option<String> {
        let value = self.value.text();
        if value.chars().take(61).count() > 60 || value.contains(['\r', '\n']) {
            return None;
        }
        let op = self.operator.text().strip_suffix('=')?;
        if op.is_empty() {
            return Some(format!("Use a new variable for {value}."));
        }
        let needs_parens = match self.value.kind() {
            NodeKind::Name | NodeKind::Literal | NodeKind::Interpolated | NodeKind::Paren => false,
            NodeKind::Chain => nodes(self.value).nth(1).is_none(),
            _ => true,
        };
        Some(if needs_parens {
            format!("Use a new variable for {name} {op} ({value}).")
        } else {
            format!("Use a new variable for {name} {op} {value}.")
        })
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn initializer_value(
        &mut self,
        name: Token<'a>,
        value: Node<'a>,
        expected: &ValueType,
    ) -> Option<Known> {
        if self.has_failure(value) {
            return None;
        }
        if let Some(input) = self.contract_input(value, expected, Some(name.range())) {
            let expected = *expected;
            self.defer_effect([input], move |body| {
                body.initializer_value(name, value, &expected);
            });
            return None;
        }
        let actual = self.type_for_contract(value, expected)?;
        if !self.types.same(actual, *expected) {
            self.assignment_value_error(
                name.text(),
                name.range(),
                MessageType::at(*expected, None),
                self.message_type(value, actual),
                Some(name),
            );
            return None;
        }
        (!matches!(self.type_state(value), TypeState::Later(_)))
            .then(|| self.known_value(value))
            .flatten()
    }

    pub(super) fn fixed_assignment_context(
        &mut self,
        parent: Node<'_>,
        child: Node<'_>,
    ) -> Option<Expected> {
        if parent.kind() != NodeKind::Assignment {
            return None;
        }
        let (target, operator, rhs) = assignment(parent)?;
        if rhs.id() != child.id() || target.kind() == NodeKind::Name {
            return None;
        }
        if operator.text() == "="
            && let Some(input) = self.inference_input(target)
        {
            self.inference.write_to(target.range(), input);
        }
        let TypeState::Known(ty) = self.type_state(target) else {
            return None;
        };
        Some(Expected {
            ty,
            direct: if operator.text() == "=" {
                Direct::Literal
            } else {
                compound(operator.text())?
            },
            origin: self
                .inference
                .receiver_place(target.range())
                .or_else(|| self.origins.get(&target.id()).map(|token| token.range())),
        })
    }

    pub(super) fn fixed_assignment(&mut self, node: Node<'a>, reachable: bool) {
        let Some((target, operator, value)) = assignment(node) else {
            return;
        };
        if operator.text() == "=" {
            self.evidence_from_wrong_dictionary_key(target, value);
            if self.has_failure(value)
                && let TypeState::Open(input) = self.type_state(target)
                && let Some(owner) = self
                    .inference
                    .element_owner(input)
                    .or_else(|| self.inference.dictionary_value_owner(input))
            {
                // The failed value could have supplied the missing item type.
                self.inference.report_type_error(owner);
            }
        }
        if self.has_failure(target) || self.has_failure(value) || self.never(value) {
            return;
        }
        let Some(direct) = compound(operator.text()) else {
            self.write_expression(target, value);
            return;
        };
        if self.reject_list_binary(node, operator, target, value) {
            return;
        }
        if let TypeState::Known(expected) = self.type_state(target)
            && let TypeState::Open(input) = self.type_state(value)
            && let Some(shape) = self.open_list_clash(input, &expected)
        {
            self.inference.report_type_error(input);
            self.binary_result(node, operator, Some(target), value, &expected, &shape);
            return;
        }
        if !self.open_inputs([target, value]).is_empty() {
            self.literals.hold(value);
        }
        let applied = self.require([target, value], move |body| {
            let expected = body.type_state(target).answer()?;
            body.select_literal(
                value,
                &Expected {
                    ty: expected,
                    direct,
                    origin: None,
                },
            );
            let input = body.type_state(value).answer()?;
            let result = body.run_value_check(node, |body| {
                body.binary_result(node, operator, Some(target), value, &expected, &input)
            })?;
            let computed = body.binary_value(
                body.known_value(target),
                body.known_value(value),
                &result,
                operator,
                reachable,
            );
            if let Err(stop) = computed {
                body.states.set(node, TypeState::checked(Err(stop)));
                return Err(stop);
            }
            body.write_place(target, Some(result));
            Err(Stop::NoValue)
        });
        if let TypeState::Later(module) = applied {
            self.literals.hold(value);
            self.leave_to(node, module);
        }
    }

    /// A wrong key does not prevent the right-hand side from typing the values.
    fn evidence_from_wrong_dictionary_key(&mut self, target: Node<'a>, value: Node<'a>) {
        if target.kind() != NodeKind::Chain || self.has_failure(value) || self.never(value) {
            return;
        }
        let mut parts = nodes(target);
        let (Some(base), Some(brackets), None) = (parts.next(), parts.next(), parts.next()) else {
            return;
        };
        if brackets.kind() != NodeKind::Brackets {
            return;
        }
        let mut indices = nodes(brackets);
        let (Some(index), None) = (indices.next(), indices.next()) else {
            return;
        };
        if let TypeState::Open(input) = self.type_state(base)
            && let Some(crate::inference::OpenItems::Dictionary(Some(key), _)) =
                self.inference.collection_kind(input)
            && super::indexing::as_range(index).is_none()
            && matches!(self.type_state(index), TypeState::Known(actual) if !self.types.same(actual, key))
        {
            self.element_evidence(input, value);
        }
    }

    pub(super) fn write_expression(&mut self, target: Node<'a>, value: Node<'a>) {
        if let Some(input) = self.inference_input(target) {
            self.inference.write_to(target.range(), input);
        }
        let owner = match self.type_state(target) {
            TypeState::Open(pending) => self
                .inference
                .element_owner(pending)
                .or_else(|| self.inference.dictionary_value_owner(pending)),
            _ => None,
        };
        // A write into an open list or dictionary waits its turn among the uses (D-45).
        if let Some(owner) = owner {
            self.element_evidence(owner, value);
        } else if let TypeState::Known(ty) = self.type_state(value) {
            self.apply_list_context(target, &ty, Some(value.range()));
        }
        let needs_value = match self.type_state(target) {
            TypeState::Known(expected) => self.contract_input(value, &expected, None).is_some(),
            _ => matches!(self.type_state(value), TypeState::Open(_)),
        };
        if needs_value || matches!(self.type_state(target), TypeState::Open(_)) {
            self.literals.hold(value);
            self.require([target, value], move |body| {
                body.check_place_value(target, value);
                Err(Stop::NoValue)
            });
        } else {
            self.check_place_value(target, value);
        }
    }

    fn check_place_value(&mut self, target: Node<'a>, value: Node<'a>) {
        let TypeState::Known(expected) = self.type_state(target) else {
            return;
        };
        self.literal_context(value, Some(&expected));
        if let Some(actual) = self.type_for_contract(value, &expected) {
            self.write_place_with_type(target, Some(self.message_type(value, actual)));
        }
    }

    pub(super) fn write_place(&mut self, target: Node<'a>, actual: Option<ValueType>) {
        self.write_place_with_type(target, actual.map(|ty| MessageType::at(ty, None)));
    }

    fn write_place_with_type(&mut self, target: Node<'a>, actual: Option<MessageType>) {
        if self.has_failure(target) || self.never(target) {
            return;
        }
        let expected = match self.type_state(target) {
            TypeState::Known(ty) => Some(ty),
            _ => None,
        };
        let origin = place_root(target).and_then(|root| {
            self.local(root.text())
                .and_then(|binding| binding.origin)
                .or_else(|| self.headers.get(root.text()).map(|header| header.first))
        });
        if let Some(expected) = &expected
            && let Some(actual) = actual
            && !self.types.same(actual.fallback, *expected)
        {
            let origin = self.origins.get(&target.id()).copied().or(origin);
            let evidence = self.inference.receiver_place(target.range());
            let expected = *expected;
            self.type_message([actual], move |body, [actual]| {
                body.assignment_type_error(
                    target.text(),
                    target.range(),
                    &expected,
                    &actual,
                    origin,
                    evidence,
                );
            });
            return;
        }
        if target.kind() == NodeKind::Name
            && let Some(origin) = origin
        {
            self.forget_default_source(origin);
        }
        if let Some(root) = place_root(target)
            && let Some(scope) = self
                .scopes
                .iter()
                .rposition(|scope| scope.contains_key(root.text()))
        {
            self.clear_callable(scope, root.text());
        }
        self.operation(
            OperationKind::Write,
            target.range(),
            origin.map(|origin| origin.range().start),
            OperationType::At(Site::Expression(target.id())),
        );
    }

    pub(super) fn assignment_value_error(
        &mut self,
        name: &'a str,
        place: Range<u32>,
        expected: MessageType,
        actual: MessageType,
        origin: Option<Token<'a>>,
    ) {
        self.type_message([expected, actual], move |body, [expected, actual]| {
            body.assignment_error(name, place, &expected, &actual, origin);
        });
    }

    pub(super) fn assignment_error(
        &mut self,
        name: &str,
        place: Range<u32>,
        expected: &ValueType,
        actual: &ValueType,
        origin: Option<Token<'_>>,
    ) {
        let evidence = self.inference.receiver_place(place.clone());
        self.assignment_type_error(name, place, expected, actual, origin, evidence);
    }

    fn assignment_type_error(
        &mut self,
        name: &str,
        place: Range<u32>,
        expected: &ValueType,
        actual: &ValueType,
        origin: Option<Token<'_>>,
        evidence: Option<Range<u32>>,
    ) {
        let (expected, actual) = (self.types.display(expected), self.types.display(actual));
        let mut error = Diagnostic::error(
            "M2030",
            format!("Cannot assign {actual} to {name} of type {expected}"),
        )
        .at(Span::new(self.source, place));
        if let Some(evidence) = evidence {
            error = error.with_related("Item type inferred here", Span::new(self.source, evidence));
        } else if let Some(origin) = origin {
            error = error.with_related(
                format!("{expected} declared here"),
                Span::new(self.source, origin.range()),
            );
        }
        self.checked.diagnostics.push(error);
    }

    pub(super) fn constant_assignment(&mut self, assignment: Node<'a>) -> bool {
        use NodeKind::{List, Tuple};
        let mut syntax = assignment.children();
        let mut targets = Vec::new();
        let mut operator = None;
        for part in syntax.by_ref() {
            match part {
                Element::Node(target) => targets.push(target),
                Element::Token(op) if op.text().ends_with('=') => {
                    operator = Some(op);
                    break;
                }
                _ => {}
            }
        }
        let rhs = syntax.find_map(|part| match part {
            Element::Node(rhs) => Some(rhs),
            _ => None,
        });
        let update = operator.zip(rhs);
        let mut rejected = false;
        targets.reverse();
        while let Some(target) = targets.pop() {
            if matches!(target.kind(), List | Tuple) {
                let start = targets.len();
                targets.extend(nodes(target));
                targets[start..].reverse();
                continue;
            }
            if let Some(place) = self.constant_place(target) {
                self.constant_write(
                    place,
                    target.kind() == NodeKind::Name,
                    update.map(|(operator, value)| ConstantUpdate { operator, value }),
                );
                rejected = true;
            }
        }
        rejected
    }

    pub(super) fn constant_place(&self, target: Node<'a>) -> Option<ConstantPlace<'a>> {
        let base = place_root(target)?;
        let origin = self.shadowed_constant(base.text())?;
        let pending = match self.local(base.text()).map(|binding| &binding.state) {
            Some(TypeState::Open(pending)) => Some(*pending),
            _ => None,
        };
        Some(ConstantPlace {
            base,
            origin,
            pending,
        })
    }

    pub(super) fn constant_write(
        &mut self,
        ConstantPlace {
            base,
            origin,
            pending,
        }: ConstantPlace<'a>,
        reassign: bool,
        update: Option<ConstantUpdate<'a>>,
    ) -> Failure {
        if let Some(pending) = pending {
            self.inference.report_type_error(pending);
        }
        let name = base.text();
        let message = if reassign {
            format!("Cannot reassign {name}")
        } else {
            format!("Cannot write through {name}")
        };
        let mut error = Diagnostic::error("M2001", message)
            .at(Span::new(self.source, base.range()))
            .with_related("declared", Span::new(self.source, origin.range()))
            .with_cause(format!("{name} is a constant."));
        if reassign && let Some(help) = update.and_then(|update| update.advice(name)) {
            error = error.with_help(help);
        }
        self.report_error(error)
    }
}

pub(super) fn place_root(mut node: Node<'_>) -> Option<Token<'_>> {
    loop {
        match node.kind() {
            NodeKind::Name => return words(node).next(),
            NodeKind::Paren => node = nodes(node).next()?,
            NodeKind::Chain => {
                let mut parts = nodes(node);
                let base = parts.next()?;
                if !parts.all(|part| matches!(part.kind(), NodeKind::Brackets | NodeKind::Member)) {
                    return None;
                }
                node = base;
            }
            _ => return None,
        }
    }
}
