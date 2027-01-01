//! Track which declaration supplies a callable value without making it part of the type.

use super::{Body, chain_base, nodes, tokens};
use crate::scalar::Known;
use std::collections::HashMap;
use syntax::{Node, NodeKind};

/// A known function or a list literal with known functions in some of its slots.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CallableValue {
    Function(usize),
    List(usize),
}

impl CallableValue {
    pub(super) fn function(self) -> Option<usize> {
        match self {
            Self::Function(id) => Some(id),
            Self::List(_) => None,
        }
    }
}

/// Values at expression occurrences, with list slots shared through binding copies.
#[derive(Default)]
pub(super) struct Origins {
    values: HashMap<usize, CallableValue>,
    lists: HashMap<usize, Vec<Option<usize>>>,
}

impl Origins {
    pub(super) fn at(&self, node: Node<'_>) -> Option<CallableValue> {
        self.values.get(&node.id()).copied()
    }

    /// The one function that the value of this expression can be.
    fn function(&self, node: Node<'_>) -> Option<usize> {
        self.at(node).and_then(CallableValue::function)
    }

    pub(super) fn save(&mut self, node: Node<'_>, value: Option<CallableValue>) {
        if let Some(value) = value {
            self.values.insert(node.id(), value);
        }
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn read_callable(&mut self, node: Node<'a>, parent: Option<Node<'a>>) {
        let name = node.text();
        let Some(scope) = self
            .scopes
            .iter()
            .rposition(|scope| scope.contains_key(name))
        else {
            return;
        };
        let Some(value) = self.scopes[scope][name].callable else {
            return;
        };
        // Captured or loop-carried values need more than one walk to prove an origin.
        if scope >= self.first_scope && !self.loop_carries_callable(scope) {
            self.callable_origins.save(node, Some(value));
        }
        let lent = parent.is_some_and(|parent| {
            parent.kind() == NodeKind::Prefix && tokens(parent).any(|token| token.text() == "write")
        });
        let whole_list = matches!(value, CallableValue::List(_))
            && !parent.is_some_and(|chain| {
                chain_base(chain, node)
                    && nodes(chain).nth(1).is_some_and(|part| {
                        let mut indices = nodes(part);
                        part.kind() == NodeKind::Brackets
                            && indices
                                .next()
                                .is_some_and(|index| super::indexing::as_range(index).is_none())
                            && indices.next().is_none()
                    })
            });
        // Either can put another function behind this name.
        if lent || whole_list {
            self.clear_callable(scope, name);
        }
    }

    pub(super) fn clear_callable(&mut self, scope: usize, name: &'a str) {
        if self.scopes[scope][name].callable.is_some() {
            self.before_change(scope, name);
            self.scopes[scope]
                .get_mut(name)
                .expect("existing binding")
                .callable = None;
        }
    }

    pub(super) fn save_callable_expression(&mut self, node: Node<'a>) {
        if self.has_failure(node) {
            return;
        }
        let value = match node.kind() {
            NodeKind::Paren => nodes(node)
                .next()
                .and_then(|value| self.callable_origins.at(value)),
            NodeKind::Conditional => {
                let first = nodes(node)
                    .next()
                    .and_then(|value| self.callable_origins.at(value));
                first.filter(|_| {
                    first
                        == nodes(node)
                            .nth(2)
                            .and_then(|value| self.callable_origins.at(value))
                })
            }
            NodeKind::List => {
                let origins = &mut self.callable_origins;
                if nodes(node).any(|value| origins.function(value).is_some()) {
                    let items = nodes(node).map(|value| origins.function(value)).collect();
                    origins.lists.insert(node.id(), items);
                    Some(CallableValue::List(node.id()))
                } else {
                    None
                }
            }
            _ => None,
        };
        self.callable_origins.save(node, value);
    }

    pub(super) fn indexed_callable(
        &self,
        value: Option<CallableValue>,
        brackets: Node<'a>,
    ) -> Option<CallableValue> {
        let CallableValue::List(id) = value? else {
            return None;
        };
        let items = self.callable_origins.lists.get(&id)?;
        let mut indices = nodes(brackets);
        let index = indices.next()?;
        if indices.next().is_some() {
            return None;
        }
        let function = if let Some(Known::Integer(value)) = self.known_value(index) {
            let magnitude = usize::try_from(value.magnitude).ok()?;
            let offset = if value.negative {
                items.len().checked_sub(magnitude)?
            } else {
                magnitude
            };
            (*items.get(offset)?)?
        } else {
            let first = (*items.first()?)?;
            items
                .iter()
                .all(|item| *item == Some(first))
                .then_some(first)?
        };
        Some(CallableValue::Function(function))
    }
}
