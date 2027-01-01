//! Carry only changed bindings across reachable control-flow edges.

use super::{
    Binding, Body,
    context::{Direct, Expected},
    flow::BlockId,
    nodes, tokens,
};
use crate::{inference::Inference, types::ValueType};
use report::{Diagnostic, Span};
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::ops::Range;
use syntax::{Node, NodeKind};

/// A scope slot identifies a binding even if an inner scope uses the same name.
type Slot<'a> = (usize, &'a str);
type Changes<'a> = HashMap<Slot<'a>, Binding<'a>>;

/// Entry state and the type evidence collected at a graph target.
pub(super) struct Join<'a> {
    node: Node<'a>,
    scope_count: usize,
    pub(super) target: BlockId,
    undo: Changes<'a>,
    paths: usize,
    exits: HashMap<Slot<'a>, Agreement<'a>>,
    loop_edges: Option<LoopEdges<'a>>,
}

/// One header disagreement per binding and the reachable breaks that supply a result.
#[derive(Default)]
struct LoopEdges<'a> {
    header: Option<BlockId>,
    rejected: HashMap<Slot<'a>, (Node<'a>, Binding<'a>)>,
    breaks: Vec<Node<'a>>,
    expected: Option<Expected>,
}

/// At most two different types are needed to explain a conflict.
struct Agreement<'a> {
    first: Binding<'a>,
    conflict: Option<Binding<'a>>,
    paths: usize,
}

impl<'a> Body<'a, '_> {
    pub(super) fn begin_join(
        &mut self,
        node: Node<'a>,
        entry: BlockId,
        expected: Option<&Expected>,
    ) {
        self.joins.push(Join {
            node,
            scope_count: self.scopes.len() - usize::from(node.kind() == NodeKind::For),
            target: self.graph.target(entry),
            undo: HashMap::new(),
            paths: 0,
            exits: HashMap::new(),
            loop_edges: is_loop(node.kind()).then(|| LoopEdges {
                expected: expected
                    .filter(|expected| {
                        node.kind() == NodeKind::Loop
                            && !matches!(expected.direct, Direct::Compound { .. })
                    })
                    .cloned(),
                ..LoopEdges::default()
            }),
        });
    }

    pub(super) fn loop_header(&mut self, from: BlockId) -> BlockId {
        let header = self.graph.target(from);
        self.graph.jump(from, header);
        if let Some(edges) = self
            .joins
            .last_mut()
            .and_then(|join| join.loop_edges.as_mut())
        {
            edges.header = Some(header);
        }
        header
    }

    pub(super) fn before_change(&mut self, scope: usize, name: &'a str) {
        if let Some(join) = self.joins[self.first_join..].last_mut()
            && scope < join.scope_count
        {
            join.undo
                .entry((scope, name))
                .or_insert_with(|| self.scopes[scope][name].clone());
        }
    }

    pub(super) fn finish_arm(&mut self, suite: Node<'a>, end: Option<BlockId>) {
        if self.joins.len() == self.first_join {
            return;
        }
        let index = self.joins.len() - 1;
        if self.joins[index].loop_edges.is_some() {
            if let Some(end) = end {
                self.save_loop_edge(index, suite, end);
            }
            self.restore_region();
        } else {
            let changes = self.restore_region();
            self.arrive(index, end, changes);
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

    fn arrive(&mut self, index: usize, end: Option<BlockId>, changes: Changes<'a>) -> bool {
        let join = &mut self.joins[index];
        if end.is_none_or(|end| !self.graph.jump(end, join.target)) {
            return false;
        }
        join.paths += 1;
        for (slot, binding) in changes {
            match join.exits.entry(slot) {
                Entry::Vacant(entry) => {
                    entry.insert(Agreement {
                        first: binding,
                        conflict: None,
                        paths: 1,
                    });
                }
                Entry::Occupied(mut entry) => {
                    compare_path(&self.inference, entry.get_mut(), binding);
                }
            }
        }
        true
    }

    pub(super) fn join_implicit_edge(&mut self, end: Option<BlockId>) {
        self.arrive(self.joins.len() - 1, end, Changes::new());
    }

    pub(super) fn loop_index(&self, first_join: usize) -> Option<usize> {
        (first_join..self.joins.len())
            .rev()
            .find(|&index| self.joins[index].loop_edges.is_some())
    }

    pub(super) fn break_context(&self) -> Option<Expected> {
        self.joins[self.loop_index(self.first_join)?]
            .loop_edges
            .as_ref()?
            .expected
            .clone()
    }

    pub(super) fn save_loop_edge(&mut self, index: usize, node: Node<'a>, end: BlockId) {
        let depth = self.joins[index].scope_count;
        if node.kind() == NodeKind::Break {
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
            if !self.arrive(index, Some(end), changes) {
                return;
            }
            if self.joins[index].node.kind() == NodeKind::Loop {
                let edges = self.joins[index].loop_edges.as_mut().expect("break target");
                edges.breaks.push(node);
            }
            return;
        }

        let (loop_join, inner) = self.joins[index..].split_first_mut().expect("loop join");
        let edges = loop_join.loop_edges.as_mut().expect("back edge target");
        let Some(header) = edges.header else {
            self.graph.stop(end, node);
            return;
        };
        if !self.graph.jump(end, header) {
            return;
        }
        // The first undo entry is the type at the header. Unchanged slots
        // cannot disagree, so a back edge needs no snapshot of its bindings.
        for changes in std::iter::once(&loop_join.undo).chain(inner.iter().map(|join| &join.undo)) {
            for (&(scope, name), entry) in changes {
                let slot = (scope, name);
                if scope >= depth || edges.rejected.contains_key(&slot) {
                    continue;
                }
                let first = loop_join
                    .undo
                    .get(&slot)
                    .or_else(|| inner.iter().find_map(|join| join.undo.get(&slot)))
                    .unwrap_or(entry);
                let state = &self.scopes[scope][name];
                if binding_type(&self.inference, first)
                    .zip(binding_type(&self.inference, state))
                    .is_some_and(|(a, b)| a != b)
                {
                    edges.rejected.insert(slot, (node, state.clone()));
                }
            }
        }
    }

    pub(super) fn finish_join(&mut self) -> Option<BlockId> {
        let join = self.joins.pop().expect("active type join");
        let node = join.node;
        let mut rejected = HashSet::new();
        if let Some(edges) = join.loop_edges {
            let mut disagreements: Vec<_> = edges.rejected.into_iter().collect();
            disagreements.sort_unstable_by_key(|((scope, name), _)| (*scope, *name));
            for ((scope, name), (site, state)) in disagreements {
                let entry = &self.scopes[scope][name].clone();
                let edge = if site.kind() == NodeKind::Continue {
                    "continue back edge"
                } else {
                    "fallthrough back edge"
                };
                self.join_error(node, name, entry, &state, edge);
                rejected.insert((scope, name));
            }
            if node.kind() == NodeKind::Loop {
                self.loop_result(node, edges.breaks, edges.expected);
            }
        }
        self.join_exits(node, join.exits, join.paths, &rejected);
        for (scope, name) in rejected {
            self.before_change(scope, name);
            self.scopes[scope]
                .get_mut(name)
                .expect("loop entry binding")
                .failed = true;
        }
        self.graph.after(join.target)
    }

    fn loop_result(&mut self, node: Node<'a>, breaks: Vec<Node<'a>>, expected: Option<Expected>) {
        let peer = expected.map(|expected| expected.ty).or_else(|| {
            self.peer_type(
                breaks
                    .iter()
                    .filter_map(|&jump| nodes(jump).next())
                    .filter(|value| !self.failed.contains(&value.id())),
            )
        });
        let mut first = None;
        let mut conflict = None;
        for jump in breaks {
            let value = match nodes(jump).next() {
                Some(value) if !self.failed.contains(&value.id()) => self
                    .type_with_peer(value, peer.as_deref().unwrap_or(""), false)
                    .map(|ty| (value.range(), ty)),
                Some(_) => None,
                None => Some((join_place(jump), "unit".into())),
            };
            if let Some((place, ty)) = value {
                match &first {
                    None => first = Some((place, ty)),
                    Some((_, first_ty)) if first_ty != &ty => {
                        conflict.get_or_insert((place, ty));
                    }
                    _ => {}
                }
            }
        }
        let Some((place, ty)) = first else { return };
        if let Some((other, other_ty)) = conflict {
            self.checked.diagnostics.push(
                Diagnostic::error(
                    "M2031",
                    format!("Loop breaks have different result types: {ty} and {other_ty}"),
                )
                .at(Span::new(self.source, join_place(node)))
                .with_related(format!("Break returns {ty}"), Span::new(self.source, place))
                .with_related(
                    format!("Break returns {other_ty}"),
                    Span::new(self.source, other),
                ),
            );
        } else {
            self.remember(node, ty);
        }
    }

    fn join_exits(
        &mut self,
        node: Node<'a>,
        exits: HashMap<Slot<'a>, Agreement<'a>>,
        count: usize,
        rejected: &HashSet<Slot<'a>>,
    ) {
        let mut agreement: Vec<_> = exits.into_iter().collect();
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
                compare_path(
                    &self.inference,
                    &mut result,
                    self.scopes[scope][name].clone(),
                );
            }
            if let Some(other) = result.conflict {
                self.join_error(node, name, &result.first, &other, "exit");
                result.first.failed = true;
            }
            self.before_change(scope, name);
            self.scopes[scope].insert(name, result.first);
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
        let message = match node.kind() {
            NodeKind::If => format!("{name} has different types after this if"),
            NodeKind::Match => format!("{name} has different types after this match"),
            _ => format!("{name} has different types on the loop's {edge}"),
        };
        let mut error = Diagnostic::error("M2031", message)
            .at(Span::new(self.source, join_place(node)))
            .with_help("Keep the same type on both paths, or use different variables.");
        let mut origins = [a, b]
            .into_iter()
            .filter_map(|binding| {
                let ty = binding_type(&self.inference, binding)?;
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

fn compare_path<'a>(
    inference: &Inference<'a>,
    agreement: &mut Agreement<'a>,
    incoming: Binding<'a>,
) {
    agreement.paths += 1;
    let current = binding_type(inference, &agreement.first);
    let next = binding_type(inference, &incoming);
    if current.is_some() && next.is_some() && current != next {
        agreement.conflict.get_or_insert(incoming);
    } else if current.is_none() && next.is_some() {
        agreement.first = incoming;
    }
}

fn binding_type(inference: &Inference<'_>, binding: &Binding<'_>) -> Option<ValueType> {
    if binding.failed {
        None
    } else {
        binding
            .ty
            .clone()
            .or_else(|| inference.known(binding.pending?))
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
