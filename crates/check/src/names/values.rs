//! Track compile-time scalar values and skip reporting failures on excluded paths.

use super::{Body, comparison::Comparison, nodes, tokens};
use crate::{
    numbers::integer_type,
    scalar::{Integer, Known},
    types::ValueType,
};
use report::{Diagnostic, Span};
use syntax::{Node, NodeKind, Token};

/// Reachability of a node and whether its preceding children exclude the next one.
pub(super) struct Path<'a> {
    pub(super) reachable: bool,
    previous: Option<Node<'a>>,
    stop: bool,
    logical_stop: Option<bool>,
    comparison: Option<Comparison<'a>>,
}

impl<'a> Path<'a> {
    pub(super) fn new(node: Node<'a>, reachable: bool) -> Self {
        Self {
            reachable,
            previous: None,
            stop: false,
            logical_stop: logical(node),
            comparison: (node.kind() == NodeKind::Comparison).then(|| Comparison::new(node)),
        }
    }

    pub(super) fn enter(
        &mut self,
        body: &mut Body<'a, '_>,
        parent: Node<'a>,
        child: Node<'a>,
    ) -> bool {
        use NodeKind::{Else, ElseIf, If, Suite, While};
        let previous = self.previous.replace(child);
        if let Some(comparison) = &mut self.comparison {
            if let Some(previous) = previous {
                comparison.operand(body, previous);
            }
            return self.reachable && !comparison.stopped();
        }
        if !self.reachable || self.stop {
            return false;
        }
        let Some(previous) = previous else {
            return true;
        };
        if parent.kind() == Suite && !body.flows_through(previous) {
            self.stop = true;
            return false;
        }
        let truth = |node| body.known_value(node).and_then(Known::boolean);
        if parent.kind() == NodeKind::Conditional {
            let mut parts = nodes(parent);
            let Some(first) = parts.next() else {
                return true;
            };
            return match parts.next().and_then(truth) {
                Some(yes) => yes == (child.id() == first.id()),
                None => true,
            };
        }
        if let Some(stop) = self.logical_stop
            && truth(previous) == Some(stop)
        {
            self.stop = true;
            return false;
        }
        match (parent.kind(), child.kind()) {
            (If | ElseIf | While, Suite) if body.aborts.contains(&previous.id()) => {
                self.stop = true;
                false
            }
            (If | ElseIf | While, Suite) => truth(previous) != Some(false),
            (If, ElseIf | Else) => {
                let condition = if previous.kind() == ElseIf {
                    nodes(previous).next()
                } else {
                    nodes(parent).next()
                };
                self.stop = condition.is_some_and(|condition| {
                    body.aborts.contains(&condition.id()) || truth(condition) == Some(true)
                });
                !self.stop
            }
            _ => true,
        }
    }

    pub(super) fn finish(&mut self, body: &mut Body<'a, '_>, node: Node<'a>) {
        if let (Some(comparison), Some(last)) = (&mut self.comparison, self.previous) {
            comparison.operand(body, last);
            body.remember_value(node, comparison.result());
        }
    }
}

pub(super) fn logical(node: Node<'_>) -> Option<bool> {
    if node.kind() != NodeKind::Binary {
        return None;
    }
    match tokens(node).next()?.text() {
        "and" => Some(false),
        "or" => Some(true),
        _ => None,
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn always_traps(&self, node: Node<'_>) -> bool {
        let mut parts = nodes(node);
        let Some(callee) = parts.next().filter(|part| part.kind() == NodeKind::Name) else {
            return false;
        };
        let name = callee.text();
        if !matches!(name, "panic" | "assert")
            || self.local(name).is_some()
            || self.headers.contains_key(name)
        {
            return false;
        }
        let Some(args) = parts
            .next()
            .filter(|part| part.kind() == NodeKind::Arguments)
        else {
            return false;
        };
        let mut values = nodes(args);
        let Some(value) = values.next() else {
            return false;
        };
        !self.failed.contains(&value.id())
            && values.next().is_none()
            && if name == "panic" {
                self.expression_type(value).as_deref() == Some("str")
            } else {
                self.known_value(value).and_then(Known::boolean) == Some(false)
            }
    }

    pub(super) fn known_value(&self, node: Node<'_>) -> Option<Known> {
        if self.failed.contains(&node.id()) {
            return None;
        }
        if let Some(value) = self.known.get(&node.id()) {
            return Some(*value);
        }
        if node.kind() == NodeKind::Literal {
            match node.text() {
                "True" => return Some(Known::Bool(true)),
                "False" => return Some(Known::Bool(false)),
                _ => {}
            }
        }
        let number = self.literals.number(node)?;
        Known::number(number, &self.expression_type(node)?)
    }

    pub(super) fn remember_value(&mut self, node: Node<'_>, value: Option<Known>) {
        if let Some(value) = value {
            self.known.insert(node.id(), value);
        }
    }

    pub(super) fn known_arithmetic(
        &mut self,
        left: Option<Known>,
        right: Option<Known>,
        ty: &str,
        operator: Token<'_>,
        reachable: bool,
    ) -> Option<Known> {
        if matches!(operator.text(), "//" | "%") {
            return self.integer_division(left, right, ty, operator, reachable);
        }
        if reachable && (left.is_none() || right.is_none()) && integer_type(ty).is_some() {
            self.checked
                .guarded_operations
                .record(operator.range(), ty.into());
        }
        let value = left?.arithmetic(right?, operator.text(), ty);
        self.operation_value(value, operator, reachable)
    }

    fn operation_value(
        &mut self,
        value: Result<Option<Known>, String>,
        operator: Token<'_>,
        reachable: bool,
    ) -> Option<Known> {
        match value {
            Ok(value) => value,
            Err(message) => {
                if reachable {
                    self.checked.diagnostics.push(
                        Diagnostic::error("M2012", message)
                            .at(Span::new(self.source, operator.range())),
                    );
                }
                None
            }
        }
    }

    pub(super) fn unary_or_paren(
        &mut self,
        node: Node<'_>,
        inner: Node<'_>,
        reachable: bool,
    ) -> Option<ValueType> {
        let ty = self.expression_type(inner)?;
        // A literal wrapper can still take context from a containing operator.
        if self.literals.number(node).is_some() {
            return Some(ty);
        }
        let known = self.known_value(inner);
        let value =
            if node.kind() == NodeKind::Paren {
                known
            } else {
                let operator = tokens(node).next()?;
                match operator.text() {
                    "+" => known,
                    "-" => {
                        if reachable && known.is_none() && integer_type(&ty).is_some() {
                            self.checked
                                .guarded_operations
                                .record(operator.range(), ty.clone());
                        }
                        known.and_then(|value| {
                            self.operation_value(value.negate(&ty), operator, reachable)
                        })
                    }
                    "not" => {
                        if ty.as_ref() != "bool" && !self.failed.contains(&inner.id()) {
                            self.boolean_error(operator, &ty);
                            return None;
                        }
                        known
                            .and_then(Known::boolean)
                            .map(|value| Known::Bool(!value))
                    }
                    "~" => {
                        let Some((signed, width)) = integer_type(&ty) else {
                            self.checked.diagnostics.push(
                                Diagnostic::error(
                                    "M2014",
                                    format!("~ requires an integer operand, found {ty}"),
                                )
                                .at(Span::new(self.source, operator.range())),
                            );
                            return None;
                        };
                        match known {
                            Some(Known::Integer(value)) => Some(Known::Integer(
                                Integer::from_bits(!value.bits(), signed, width),
                            )),
                            _ => None,
                        }
                    }
                    _ => None,
                }
            };
        self.remember_value(node, value);
        Some(ty)
    }

    pub(super) fn check_logic(&mut self, node: Node<'_>) -> Option<ValueType> {
        let stop = logical(node)?;
        let first = tokens(node).next()?;
        let mut operators = std::iter::once(first).chain(tokens(node));
        let mut value = Some(!stop);
        let mut last = first;
        for child in nodes(node) {
            last = operators.next().unwrap_or(last);
            if let Some(ty) = self.expression_type(child)
                && ty.as_ref() != "bool"
                && !self.failed.contains(&child.id())
            {
                self.boolean_error(last, &ty);
                return None;
            }
            if value == Some(!stop) {
                value = self.known_value(child).and_then(Known::boolean);
            }
        }
        self.remember_value(node, value.map(Known::Bool));
        Some("bool".into())
    }

    fn boolean_error(&mut self, operator: Token<'_>, ty: &str) {
        self.checked.diagnostics.push(
            Diagnostic::error(
                "M2014",
                format!("{} requires bool, found {ty}", operator.text()),
            )
            .at(Span::new(self.source, operator.range())),
        );
    }
}
