//! Carry only changed bindings across reachable control-flow edges.

use super::{Binding, Body, nodes, tokens};
use crate::{scalar::Known, types::ValueType};
use report::{Diagnostic, Span};
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::ops::Range;
use syntax::{Node, NodeKind};

/// A scope slot identifies a binding even if an inner scope uses the same name.
type Slot<'a> = (usize, &'a str);
type Changes<'a> = HashMap<Slot<'a>, Binding<'a>>;

/// Undo log of the current arm and its completed, continuing predecessors.
pub(super) struct Join<'a> {
    scope_count: usize,
    undo: Changes<'a>,
    exits: Vec<Changes<'a>>,
    loop_edges: Option<LoopEdges<'a>>,
}

/// State on loop back edges and at breaks before their local bindings expire.
#[derive(Default)]
struct LoopEdges<'a> {
    back: Vec<(Node<'a>, Changes<'a>)>,
    breaks: Vec<Changes<'a>>,
    values: Vec<(Range<u32>, ValueType)>,
}

/// At most two different types are needed to explain a conflict.
struct Agreement<'a> {
    first: Binding<'a>,
    conflict: Option<Binding<'a>>,
    paths: usize,
}

impl<'a> Body<'a, '_> {
    pub(super) fn begin_join(&mut self, node: Node<'a>) {
        self.joins.push(Join {
            scope_count: self.scopes.len() - usize::from(node.kind() == NodeKind::For),
            undo: HashMap::new(),
            exits: Vec::new(),
            loop_edges: is_loop(node.kind()).then(LoopEdges::default),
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
        let changes = self.restore_region();
        let Some(join) = self.joins.last_mut() else {
            return;
        };
        if continues {
            if let Some(edges) = &mut join.loop_edges {
                edges.back.push((suite, changes));
            } else {
                join.exits.push(changes);
            }
        }
    }

    fn restore_region(&mut self) -> Changes<'a> {
        self.joins
            .last_mut()
            .into_iter()
            .flat_map(|join| std::mem::take(&mut join.undo))
            .map(|((scope, name), entry)| {
                let binding = self.scopes[scope]
                    .get_mut(name)
                    .expect("regions preserve outer slots");
                ((scope, name), std::mem::replace(binding, entry))
            })
            .collect()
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
        self.join_exits(node, join.exits, &HashSet::new());
    }

    pub(super) fn save_loop_edge(&mut self, node: Node<'a>) {
        let Some(index) = self
            .joins
            .iter()
            .rposition(|join| join.loop_edges.is_some())
        else {
            return;
        };
        let depth = self.joins[index].scope_count;
        let mut changes = Changes::new();
        for join in &self.joins[index..] {
            for &(scope, name) in join.undo.keys() {
                if scope < depth {
                    changes
                        .entry((scope, name))
                        .or_insert_with(|| self.scopes[scope][name].clone());
                }
            }
        }
        let value = if node.kind() == NodeKind::Break {
            match nodes(node).next() {
                Some(value) if self.aborts.contains(&value.id()) => return,
                Some(value) if !self.failed.contains(&value.id()) => {
                    self.expression_type(value).map(|ty| (value.range(), ty))
                }
                Some(_) => None,
                None => Some((join_place(node), "unit".into())),
            }
        } else {
            None
        };
        let edges = self.joins[index]
            .loop_edges
            .as_mut()
            .expect("loop edge has a loop");
        if node.kind() == NodeKind::Break {
            edges.breaks.push(changes);
            edges.values.extend(value);
        } else {
            edges.back.push((node, changes));
        }
    }

    pub(super) fn finish_loop(&mut self, node: Node<'a>, reachable: bool) {
        // The suite restored the entry state; all other loop exits use the same entry slots.
        let Some(mut edges) = self.joins.pop().and_then(|join| join.loop_edges) else {
            return;
        };
        if !reachable {
            return;
        }
        // A valid back edge leaves the header types unchanged, so the entry
        // types are the fixed point. A wider header would hide a rejected edge.
        let mut rejected = HashSet::new();
        for (site, back) in edges.back {
            let mut back: Vec<_> = back.into_iter().collect();
            back.sort_unstable_by_key(|((scope, name), _)| (*scope, *name));
            for ((scope, name), state) in back {
                let entry = self.scopes[scope][name].clone();
                if self
                    .binding_type(&entry)
                    .zip(self.binding_type(&state))
                    .is_some_and(|(a, b)| a != b)
                    && rejected.insert((scope, name))
                {
                    let edge = if site.kind() == NodeKind::Continue {
                        "continue back edge"
                    } else {
                        "fallthrough back edge"
                    };
                    self.join_error(node, name, &entry, &state, edge);
                }
            }
        }
        if self.loop_can_skip(node) {
            edges.breaks.push(Changes::new());
        }
        self.join_exits(node, edges.breaks, &rejected);
        for (scope, name) in rejected {
            self.before_change(scope, name);
            self.scopes[scope]
                .get_mut(name)
                .expect("loop entry binding")
                .failed = true;
        }
        if node.kind() == NodeKind::Loop {
            self.loop_result(node, edges.values);
        }
    }

    fn loop_result(&mut self, node: Node<'a>, mut values: Vec<(Range<u32>, ValueType)>) {
        values.sort_by_key(|(place, _)| place.start);
        let Some((place, ty)) = values.first() else {
            return;
        };
        if let Some((other, other_ty)) = values.iter().find(|(_, actual)| actual != ty) {
            self.checked.diagnostics.push(
                Diagnostic::error(
                    "M2031",
                    format!("Loop breaks have different result types: {ty} and {other_ty}"),
                )
                .at(Span::new(self.source, join_place(node)))
                .with_related(
                    format!("Break returns {ty}"),
                    Span::new(self.source, place.clone()),
                )
                .with_related(
                    format!("Break returns {other_ty}"),
                    Span::new(self.source, other.clone()),
                ),
            );
        } else {
            self.remember(node, ty.clone());
        }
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

    fn join_exits(
        &mut self,
        node: Node<'a>,
        exits: Vec<Changes<'a>>,
        rejected: &HashSet<Slot<'a>>,
    ) {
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
            if rejected.contains(&(scope, name)) {
                continue;
            }
            if result.paths < count {
                self.compare_path(&mut result, self.scopes[scope][name].clone());
            }
            if let Some(other) = result.conflict {
                self.join_error(node, name, &result.first, &other, "exit");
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

    fn join_error(
        &mut self,
        node: Node<'a>,
        name: &str,
        a: &Binding<'a>,
        b: &Binding<'a>,
        edge: &str,
    ) {
        let message = if node.kind() == NodeKind::If {
            format!("{name} has different types after this if")
        } else {
            format!("{name} has different types on the loop's {edge}")
        };
        let mut error = Diagnostic::error("M2031", message)
            .at(Span::new(self.source, join_place(node)))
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

fn join_place(node: Node<'_>) -> Range<u32> {
    tokens(node)
        .find(|token| token.text() != "parallel")
        .map_or_else(|| node.range(), |token| token.range())
}

pub(super) fn is_loop(kind: NodeKind) -> bool {
    matches!(kind, NodeKind::While | NodeKind::For | NodeKind::Loop)
}
