//! Carry only changed bindings across reachable control-flow edges.

use super::{Binding, Body, nodes, tokens};
use crate::{scalar::Known, types::ValueType};
use report::{Diagnostic, Span};
use std::collections::{HashMap, hash_map::Entry};
use syntax::{Node, NodeKind};

/// A scope slot identifies a binding even if an inner scope uses the same name.
type Slot<'a> = (usize, &'a str);
type Changes<'a> = HashMap<Slot<'a>, Binding<'a>>;

/// Undo log of the current arm and its completed, continuing predecessors.
pub(super) struct Join<'a> {
    scope_count: usize,
    undo: Changes<'a>,
    exits: Vec<Changes<'a>>,
}

/// At most two different types are needed to explain a conflict.
struct Agreement<'a> {
    first: Binding<'a>,
    conflict: Option<Binding<'a>>,
    paths: usize,
}

impl<'a> Body<'a, '_> {
    pub(super) fn begin_join(&mut self) {
        self.joins.push(Join {
            scope_count: self.scopes.len(),
            undo: HashMap::new(),
            exits: Vec::new(),
        });
    }

    pub(super) fn before_change(&mut self, scope: usize, name: &'a str) {
        if let Some(join) = self.joins.last_mut()
            && scope < join.scope_count
        {
            join.undo
                .entry((scope, name))
                .or_insert_with(|| self.scopes[scope][name].clone());
        }
    }

    pub(super) fn finish_arm(&mut self, suite: Node<'a>, reachable: bool) {
        let continues = reachable && self.flows_through(suite);
        let Some(join) = self.joins.last_mut() else {
            return;
        };
        let mut changes = Changes::new();
        for ((scope, name), entry) in std::mem::take(&mut join.undo) {
            let binding = self.scopes[scope]
                .get_mut(name)
                .expect("arm does not remove outer bindings");
            let state = std::mem::replace(binding, entry);
            if continues {
                changes.insert((scope, name), state);
            }
        }
        if continues {
            join.exits.push(changes);
        }
    }

    pub(super) fn finish_if(&mut self, node: Node<'a>, reachable: bool) {
        let Some(mut join) = self.joins.pop() else {
            return;
        };
        if !reachable {
            return;
        }
        if self.has_implicit_arm(node) {
            join.exits.push(Changes::new());
        }
        self.join_exits(node, join.exits);
    }

    fn has_implicit_arm(&self, node: Node<'_>) -> bool {
        let mut parts = nodes(node);
        let initial = parts.next();
        let cuts_off = |condition: Node<'_>| {
            self.aborts.contains(&condition.id())
                || self.known_value(condition).and_then(Known::boolean) == Some(true)
        };
        !initial.is_some_and(cuts_off)
            && !parts.any(|part| match part.kind() {
                NodeKind::Else => true,
                NodeKind::ElseIf => nodes(part).next().is_some_and(cuts_off),
                _ => false,
            })
    }

    fn join_exits(&mut self, node: Node<'a>, exits: Vec<Changes<'a>>) {
        let count = exits.len();
        let mut agreement: HashMap<_, Agreement<'a>> = HashMap::new();
        for path in exits {
            for (slot, binding) in path {
                match agreement.entry(slot) {
                    Entry::Vacant(entry) => {
                        entry.insert(Agreement {
                            first: binding,
                            conflict: None,
                            paths: 1,
                        });
                    }
                    Entry::Occupied(mut entry) => {
                        self.compare_path(entry.get_mut(), binding);
                    }
                }
            }
        }
        let mut agreement: Vec<_> = agreement.into_iter().collect();
        agreement.sort_unstable_by_key(|((_, name), result)| {
            (
                result.first.origin.map(|origin| origin.range().start),
                *name,
            )
        });
        for ((scope, name), mut result) in agreement {
            if result.paths < count {
                self.compare_path(&mut result, self.scopes[scope][name].clone());
            }
            if let Some(other) = result.conflict {
                self.join_error(node, name, &result.first, &other);
                result.first.failed = true;
            }
            self.before_change(scope, name);
            self.scopes[scope].insert(name, result.first);
        }
    }

    fn compare_path(&self, agreement: &mut Agreement<'a>, incoming: Binding<'a>) {
        agreement.paths += 1;
        let current = self.binding_type(&agreement.first);
        let next = self.binding_type(&incoming);
        if let (Some(current), Some(next)) = (&current, &next)
            && current != next
        {
            agreement.conflict.get_or_insert(incoming);
        } else if current.is_none() && next.is_some() {
            agreement.first = incoming;
        }
    }

    fn binding_type(&self, binding: &Binding<'_>) -> Option<ValueType> {
        if binding.failed {
            None
        } else {
            binding
                .ty
                .clone()
                .or_else(|| self.inference.known(binding.pending?))
        }
    }

    fn join_error(&mut self, node: Node<'a>, name: &str, a: &Binding<'a>, b: &Binding<'a>) {
        let primary = tokens(node)
            .next()
            .map_or_else(|| node.range(), |token| token.range());
        let mut error =
            Diagnostic::error("M2031", format!("{name} has different types after this if"))
                .at(Span::new(self.source, primary))
                .with_help("Keep the same type on both paths, or use different variables.");
        let mut origins = [a, b]
            .into_iter()
            .filter_map(|binding| {
                let ty = self.binding_type(binding)?;
                let origin = binding.type_origin.or(binding.origin)?;
                Some((origin.range(), ty))
            })
            .collect::<Vec<_>>();
        origins.sort_by_key(|(place, _)| place.start);
        for (place, ty) in origins {
            let spelling = if ty.as_ref() == "i64" { "int" } else { &ty };
            error = error.with_related(
                format!("{spelling} on this path"),
                Span::new(self.source, place),
            );
        }
        self.checked.diagnostics.push(error);
    }
}
