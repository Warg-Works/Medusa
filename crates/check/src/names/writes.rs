//! Find writes to a constant through a binding, field or index.

use super::{
    Body,
    context::{Direct, Expected, assignment, compound},
    flow::OperationKind,
    nodes, words,
};
use crate::{scalar::Known, types::ValueType};
use report::{Diagnostic, Span};
use std::ops::Range;
use syntax::{Element, Node, NodeKind, Token};

impl<'a> Body<'a, '_> {
    pub(super) fn initializer_value(
        &mut self,
        name: Token<'a>,
        value: Node<'a>,
        expected: &str,
    ) -> Option<Known> {
        if self.failed.contains(&value.id()) {
            return None;
        }
        if let Some(input) = self.contract_input(value, expected, Some(name.range())) {
            let expected = ValueType::from(expected);
            self.defer([input], move |body| {
                body.initializer_value(name, value, &expected);
                None
            });
            return None;
        }
        let actual = self.type_for_contract(value, expected)?;
        if actual.as_ref() != expected {
            self.assignment_error(name.text(), name.range(), expected, &actual, Some(name));
            return None;
        }
        self.known_value(value)
    }

    pub(super) fn fixed_assignment_context(
        &self,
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
        let ty = self.expression_type(target)?;
        Some(Expected {
            ty,
            direct: if operator.text() == "=" {
                Direct::Literal
            } else {
                compound(operator.text())?
            },
            origin: self.origins.get(&target.id()).map(|token| token.range()),
        })
    }

    pub(super) fn fixed_assignment(&mut self, node: Node<'a>, reachable: bool) {
        let Some((target, operator, value)) = assignment(node) else {
            return;
        };
        if self.failed.contains(&target.id())
            || self.failed.contains(&value.id())
            || self.never(value)
        {
            return;
        }
        let expected = self.expression_type(target);
        if operator.text() == "="
            && let Some(owner) = self
                .open_type(target)
                .and_then(|pending| self.inference.element_owner(pending))
        {
            self.element_evidence(owner, value);
        }
        let actual = if compound(operator.text()).is_some() {
            let (Some(expected), Some(input)) = (expected, self.expression_type(value)) else {
                return;
            };
            let Some(result) = self.binary_result(operator, Some(target), value, &expected, &input)
            else {
                return;
            };
            let errors = self.checked.diagnostics.len();
            self.binary_value(
                self.known_value(target),
                self.known_value(value),
                result,
                operator,
                reachable,
            );
            if self.checked.diagnostics.len() != errors {
                return;
            }
            Some(result.into())
        } else {
            self.expression_type(target)
                .and_then(|expected| self.type_for_contract(value, &expected))
        };
        self.write_place(target, actual);
    }

    pub(super) fn write_place(&mut self, target: Node<'a>, actual: Option<ValueType>) {
        if self.failed.contains(&target.id()) || self.never(target) {
            return;
        }
        let expected = self.expression_type(target);
        let origin = place_root(target).and_then(|root| {
            self.local(root.text())
                .and_then(|binding| binding.origin)
                .or_else(|| self.headers.get(root.text()).map(|header| header.first))
        });
        if let Some(expected) = &expected
            && let Some(actual) = actual
            && &actual != expected
        {
            self.assignment_error(
                target.text(),
                target.range(),
                expected,
                &actual,
                self.origins.get(&target.id()).copied().or(origin),
            );
            return;
        }
        self.operation(
            OperationKind::Write,
            target.range(),
            origin.map(|origin| origin.range().start),
            expected,
        );
    }

    pub(super) fn assignment_error(
        &mut self,
        name: &str,
        place: Range<u32>,
        expected: &str,
        actual: &str,
        origin: Option<Token<'_>>,
    ) {
        let mut error = Diagnostic::error(
            "M2030",
            format!("Cannot assign {actual} to {name} of type {expected}"),
        )
        .at(Span::new(self.source, place));
        if let Some(origin) = origin {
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
        for part in syntax.by_ref() {
            match part {
                Element::Node(target) => targets.push(target),
                Element::Token(op) if op.text().ends_with('=') => break,
                _ => {}
            }
        }
        let rhs = syntax.find_map(|part| match part {
            Element::Node(rhs) => Some(rhs),
            _ => None,
        });
        let mut rejected = false;
        targets.reverse();
        while let Some(target) = targets.pop() {
            if matches!(target.kind(), List | Tuple) {
                let start = targets.len();
                targets.extend(nodes(target));
                targets[start..].reverse();
                continue;
            }
            if let Some(base) = place_root(target)
                && let Some(declaration) = self.shadowed_constant(base.text())
            {
                self.constant_write(base, declaration, target.kind() == NodeKind::Name, rhs);
                rejected = true;
            }
        }
        rejected
    }

    pub(super) fn constant_append(&self, chain: Node<'a>) -> Option<(Token<'a>, Token<'a>)> {
        let mut parts = nodes(chain).peekable();
        let receiver = parts.next()?;
        let base = place_root(receiver)?;
        let origin = self.shadowed_constant(base.text())?;
        let mut ty = self.expression_type(receiver)?;
        while let Some(part) = parts.next() {
            match part.kind() {
                NodeKind::Brackets => ty = self.index_result(&ty, part).ok()??,
                NodeKind::Member => {
                    let name = words(part).next()?.text();
                    if parts
                        .peek()
                        .is_some_and(|part| part.kind() == NodeKind::Arguments)
                    {
                        return (name == "append" && ty.starts_with("list["))
                            .then_some((base, origin));
                    }
                    ty = self.place_field_type(&ty, name)?;
                }
                _ => return None,
            }
        }
        None
    }

    pub(super) fn constant_write(
        &mut self,
        base: Token<'a>,
        origin: Token<'a>,
        reassign: bool,
        rhs: Option<Node<'a>>,
    ) {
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
        if reassign && let Some(value) = rhs {
            error = error.with_help(format!("Use a new variable for {}.", value.text()));
        }
        self.checked.diagnostics.push(error);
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
