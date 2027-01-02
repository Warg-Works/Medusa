//! Check Boolean conditions and agree on the result type of both conditional arms.

use super::{Body, child, context::Expected, nodes, tokens};
use crate::states::{CheckResult, Stop, TypeState};
use crate::types::ValueType;
use report::{Diagnostic, Span};
use syntax::{Element, Node, NodeKind};

pub(super) fn guard(node: Node<'_>) -> Option<Node<'_>> {
    guards(node).next()
}

pub(super) fn guards(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut after_if = false;
    node.children().filter_map(move |part| {
        let follows_if = std::mem::replace(
            &mut after_if,
            matches!(part, Element::Token(token) if token.text() == "if"),
        );
        match part {
            Element::Node(condition) if follows_if => Some(condition),
            _ => None,
        }
    })
}

pub(super) fn match_values(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    child(node, NodeKind::Suite)
        .into_iter()
        .flat_map(nodes)
        .filter_map(arm_value)
}

pub(super) fn arm_value(arm: Node<'_>) -> Option<Node<'_>> {
    if tokens(arm).any(|token| token.text() == "=>") {
        nodes(arm).last()
    } else {
        None
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn check_fallback(&mut self, node: Node<'a>) -> CheckResult {
        let mut operands = nodes(node);
        let left = operands.next().ok_or(Stop::Missing)?;
        let right = operands.next().ok_or(Stop::Missing)?;
        let operator = tokens(node).next().ok_or(Stop::Missing)?;
        let state = if let Some((input, shape)) = self.open_list_shape(left) {
            self.inference.report_type_error(input);
            TypeState::Known(shape)
        } else {
            self.type_state(left)
        };
        let ty = state.answer()?;
        if self.types.is_option(&ty) {
            self.hold_peer_literals([right], "M6");
            return Err(Stop::Later("M6"));
        }
        let cause = self.failure_message(
            node.range(),
            [self.message_type(left, ty)],
            move |body, [ty]| {
                body.checked.diagnostics.push(
                    Diagnostic::error(
                        "M2014",
                        format!(
                            "?? requires an optional value, found {}",
                            body.types.display(&ty)
                        ),
                    )
                    .at(Span::new(body.source, operator.range())),
                );
            },
        );
        Err(Stop::Failed(cause))
    }

    pub(super) fn check_condition(&mut self, condition: Node<'a>) {
        if let TypeState::Open(input) = self.type_state(condition)
            && self.open_list_shape(condition).is_none()
        {
            self.defer_effect([input], move |body| {
                body.require_bool(condition);
            });
        } else {
            self.require_bool(condition);
        }
    }

    pub(super) fn match_value_type(
        &mut self,
        node: Node<'a>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let values = || match_values(node);
        use super::context::ExpectedFrom::{Peer, Place};
        let from = if expected.is_some() { Place } else { Peer };
        let context = self.peer_type(values());
        let expected = expected.map(|expected| &expected.ty).or(context.as_ref());
        let mut first: Option<(Node<'_>, ValueType)> = None;
        for value in values() {
            if self.never(value) {
                continue;
            }
            if self.has_failure(value) || !self.literal_context(value, expected) {
                return None;
            }
            let ty = self.type_with_expected(value, expected, from).ok()?;
            if let Some((earlier, earlier_ty)) = &first {
                if !self.types.same(ty, *earlier_ty) {
                    if self.types.applied_generic_alias(earlier_ty)
                        || self.types.applied_generic_alias(&ty)
                    {
                        self.leave_to(node, "M7");
                        return None;
                    }
                    self.arm_error(node, "Match", (*earlier, *earlier_ty), (value, ty));
                    return None;
                }
            } else {
                first = Some((value, ty));
            }
        }
        first.map(|(_, ty)| ty)
    }

    pub(super) fn arm_shape_clash(&self, arms: &[Node<'a>], expected: Option<&Expected>) -> bool {
        let peer = expected
            .map(|expected| expected.ty)
            .or_else(|| self.peer_type(arms.iter().copied()));
        peer.is_some_and(|peer| {
            arms.iter().copied().any(|arm| {
                self.open_list_shape(arm)
                    .is_some_and(|(input, _)| self.open_list_clash(input, &peer).is_some())
            })
        })
    }

    pub(super) fn require_bool(&mut self, condition: Node<'a>) -> bool {
        if matches!(
            self.type_state(condition),
            TypeState::Failed(_) | TypeState::Later(_)
        ) {
            return false;
        }
        if let Some(ty) = self.known_or_list_shape(condition)
            && ty != ValueType::BOOL
        {
            if let super::rules::Rule::Later(module) =
                self.type_rule(&ty, false, |base| *base == ValueType::BOOL)
            {
                self.leave_to(condition, module);
                return false;
            }
            let cause = self.failure_message(
                condition.range(),
                [self.message_type(condition, ty)],
                move |body, [ty]| {
                    body.checked.diagnostics.push(
                        Diagnostic::error(
                            "M2032",
                            format!("Condition requires bool, found {}", body.types.display(&ty)),
                        )
                        .at(Span::new(body.source, condition.range())),
                    );
                },
            );
            self.report_list_operands([condition]);
            self.mark_failed(condition, cause);
            return false;
        }
        true
    }

    pub(super) fn conditional_list_clash(
        &self,
        first: Node<'a>,
        test: Node<'a>,
        last: Node<'a>,
        expected: Option<&Expected>,
    ) -> bool {
        if !matches!(self.type_state(test), TypeState::Known(_)) {
            return false;
        }
        self.conditional_peer(first, last, expected)
            .is_some_and(|peer| {
                let states = [self.type_state(first), self.type_state(last)];
                states
                    .iter()
                    .any(|state| matches!(state, TypeState::Open(_)))
                    && states.iter().all(|state| match state {
                        TypeState::Open(input) => self.open_list_clash(*input, &peer).is_some(),
                        TypeState::Known(_) | TypeState::Never => true,
                        _ => false,
                    })
            })
    }

    fn conditional_peer(
        &self,
        first: Node<'a>,
        last: Node<'a>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        expected
            .filter(|expected| !matches!(expected.direct, super::context::Direct::Compound { .. }))
            .map(|expected| expected.ty)
            .or_else(|| self.peer_type([first, last]))
    }

    pub(super) fn conditional_type(
        &mut self,
        node: Node<'a>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let mut parts = nodes(node);
        let (first, test, last) = (parts.next()?, parts.next()?, parts.next()?);
        if !self.require_bool(test) || [first, last].iter().any(|&arm| self.has_failure(arm)) {
            return None;
        }
        if expected.is_none() && self.defer_optional_peers(node, [first, last].into_iter()) {
            return None;
        }
        let expected = expected
            .filter(|expected| !matches!(expected.direct, super::context::Direct::Compound { .. }));
        let context = self.conditional_peer(first, last, expected);
        let peer = context.as_ref();
        if self.never(first) {
            return self.type_with_optional_peer(last, peer, false).ok();
        }
        if self.never(last) {
            return self.type_with_optional_peer(first, peer, false).ok();
        }
        let open_clash = [first, last]
            .into_iter()
            .find_map(|arm| match self.type_state(arm) {
                TypeState::Open(input) => self.open_list_clash(input, peer?),
                _ => None,
            });
        let a = self.type_with_optional_peer(first, peer, false).ok()?;
        let b = self.type_with_optional_peer(last, peer, false).ok()?;
        if expected.is_some()
            && let Some(shape) = open_clash
        {
            // The return, assignment or argument owns the written contract.
            return Some(shape);
        }
        let empty = self.types.list(self.types.open_part());
        if expected.is_some_and(|expected| self.types.list_element(&expected.ty).is_none())
            && (a == empty || b == empty)
        {
            // The result's contract owns a mismatch on an as-yet untyped list.
            return Some(empty);
        }
        if !self.types.same(a, b) {
            if self.types.applied_generic_alias(&a) || self.types.applied_generic_alias(&b) {
                self.leave_to(node, "M7");
                return None;
            }
            self.arm_error(node, "Conditional", (first, a), (last, b));
            return None;
        }
        if let Some(choice) = self.condition_value(test) {
            self.remember_value(node, self.known_value(if choice { first } else { last }));
        }
        Some(a)
    }

    fn arm_error(
        &mut self,
        node: Node<'a>,
        kind: &'static str,
        first: (Node<'a>, ValueType),
        last: (Node<'a>, ValueType),
    ) {
        self.value_error(
            node,
            [
                self.message_type(first.0, first.1),
                self.message_type(last.0, last.1),
            ],
            move |body, [a, b]| {
                let (a, b) = (body.types.display(&a), body.types.display(&b));
                Diagnostic::error(
                    "M2033",
                    format!("{kind} expression has arms of type {a} and {b}"),
                )
                .at(Span::new(body.source, last.0.range()))
                .with_related(
                    format!("First arm has type {a}"),
                    Span::new(body.source, first.0.range()),
                )
            },
        );
    }
}
