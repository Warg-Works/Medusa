//! Carry only changed bindings across reachable control-flow edges.

use super::{
    Binding, Body,
    context::{Direct, Expected},
    flow::BlockId,
    nodes, tokens,
};
use crate::states::{CheckResult, Failure, Stop, TypeState};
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
    waiting: HashMap<Slot<'a>, Vec<BackEdge<'a>>>,
    changed_callables: HashSet<Slot<'a>>,
    breaks: Vec<Node<'a>>,
    expected: Option<Expected>,
}

/// The header and incoming types to compare once a back edge settles.
struct BackEdge<'a> {
    site: Node<'a>,
    header: Binding<'a>,
    incoming: Binding<'a>,
}

/// At most two different types are needed to explain a conflict.
struct Agreement<'a> {
    first: Binding<'a>,
    conflict: Option<Binding<'a>>,
    waiting: Vec<Binding<'a>>,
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
                        waiting: Vec::new(),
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

    pub(super) fn loop_scope_depth(&self, index: usize) -> usize {
        self.joins[index].scope_count
    }

    pub(super) fn leaving_iterators(&self, first: usize) -> Vec<u32> {
        self.joins[first..]
            .iter()
            .filter(|join| join.node.kind() == NodeKind::For)
            .map(|join| join.node.range().start)
            .collect()
    }

    pub(super) fn loop_carries_callable(&self, scope: usize) -> bool {
        self.joins[self.first_join..]
            .iter()
            .any(|join| scope < join.scope_count && join.loop_edges.is_some())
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
        if !self.graph.jump_back(end, header) {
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
                if first.callable != state.callable {
                    edges.changed_callables.insert(slot);
                }
                if types_disagree(&self.inference, first, state) {
                    edges.rejected.insert(slot, (node, state.clone()));
                } else if waits_for_path_types(&self.inference, first, state) {
                    edges.waiting.entry(slot).or_default().push(BackEdge {
                        site: node,
                        header: first.clone(),
                        incoming: state.clone(),
                    });
                }
            }
        }
    }

    pub(super) fn finish_join(&mut self) -> Option<BlockId> {
        let join = self.joins.pop().expect("active type join");
        let node = join.node;
        let mut rejected = HashMap::new();
        let mut changed_callables = HashSet::new();
        if let Some(edges) = join.loop_edges {
            changed_callables = edges.changed_callables;
            let mut disagreements: Vec<_> = edges.rejected.into_iter().collect();
            disagreements.sort_unstable_by_key(|((scope, name), _)| (*scope, *name));
            for ((scope, name), (site, state)) in disagreements {
                let entry = &self.scopes[scope][name].clone();
                let cause = self.join_error(node, name, entry, &state, back_edge(site));
                rejected.insert((scope, name), cause);
            }
            let mut waiting: Vec<_> = edges.waiting.into_iter().collect();
            waiting.sort_unstable_by_key(|(slot, _)| *slot);
            for (slot, edges) in waiting {
                if rejected.contains_key(&slot) {
                    continue;
                }
                let name = slot.1;
                if let Some(edge) = edges
                    .iter()
                    .find(|edge| types_disagree(&self.inference, &edge.header, &edge.incoming))
                {
                    let cause = self.join_error(
                        node,
                        name,
                        &edge.header,
                        &edge.incoming,
                        back_edge(edge.site),
                    );
                    rejected.insert(slot, cause);
                    continue;
                }
                let inputs: Vec<_> = edges
                    .iter()
                    .flat_map(|edge| [&edge.header, &edge.incoming])
                    .filter_map(|binding| match binding.state.resolve(&self.inference) {
                        TypeState::Open(pending) => Some(pending),
                        _ => None,
                    })
                    .collect();
                if !inputs.is_empty() {
                    self.defer_effect(inputs, move |body| {
                        if let Some(edge) = edges.iter().find(|edge| {
                            types_disagree(&body.inference, &edge.header, &edge.incoming)
                        }) {
                            body.join_error(
                                node,
                                name,
                                &edge.header,
                                &edge.incoming,
                                back_edge(edge.site),
                            );
                        }
                    });
                }
            }
            if node.kind() == NodeKind::Loop {
                self.loop_result(node, edges.breaks, edges.expected);
            }
        }
        self.join_exits(node, join.exits, join.paths, &rejected);
        for (scope, name) in changed_callables {
            self.clear_callable(scope, name);
        }
        for ((scope, name), cause) in rejected {
            self.before_change(scope, name);
            self.scopes[scope]
                .get_mut(name)
                .expect("loop entry binding")
                .state = TypeState::Failed(cause);
        }
        self.graph.after(join.target)
    }

    fn loop_result(&mut self, node: Node<'a>, breaks: Vec<Node<'a>>, expected: Option<Expected>) {
        let values: Vec<_> = breaks
            .iter()
            .filter_map(|&jump| nodes(jump).next())
            .collect();
        if expected.is_none() && self.defer_optional_peers(node, values.iter().copied()) {
            return;
        }
        if values.len() == breaks.len()
            && let Some(list) = self.join_open_lists(&values)
        {
            self.remember_pending(node, list);
            return;
        }
        let inputs = self.open_inputs(values.iter().copied());
        if !inputs.is_empty() {
            let shape = if values.len() == breaks.len() {
                if let [value] = values.as_slice() {
                    Some(crate::inference::Shape::Value(self.type_state(*value)))
                } else {
                    self.join_value_parts(&values)
                }
            } else {
                None
            };
            for value in values {
                self.literals.hold(value);
            }
            let result = self.defer(inputs, move |body| body.break_type(node, breaks, expected));
            if let Some(shape) = shape {
                self.inference.remember_shape(result, shape);
            }
            self.remember_pending(node, result);
        } else {
            let answer = self.break_type(node, breaks, expected);
            self.states.set(node, TypeState::checked(answer));
        }
    }

    fn break_type(
        &mut self,
        node: Node<'a>,
        breaks: Vec<Node<'a>>,
        expected: Option<Expected>,
    ) -> CheckResult {
        let values = || breaks.iter().filter_map(|&jump| nodes(jump).next());
        if let Some(cause) = self.failed_operand(values()) {
            return Err(Stop::Failed(cause));
        }
        let peer = expected
            .map(|expected| expected.ty)
            .or_else(|| self.peer_type(values()));
        let mut first = None;
        let mut conflict = None;
        for jump in breaks {
            let value = match nodes(jump).next() {
                Some(value) => match self.type_with_optional_peer(value, peer.as_ref(), false) {
                    Ok(ty) => Some((value.range(), ty)),
                    Err(Stop::Never) => None,
                    Err(stop) => return Err(stop),
                },
                None => Some((join_place(jump), ValueType::UNIT)),
            };
            if let Some((place, ty)) = value {
                match &first {
                    None => first = Some((place, ty)),
                    Some((_, first_ty)) if !self.types.same(*first_ty, ty) => {
                        conflict.get_or_insert((place, ty));
                    }
                    _ => {}
                }
            }
        }
        let (place, ty) = first.ok_or(Stop::Never)?;
        if let Some((other, other_ty)) = conflict {
            let (ty, other_ty) = (self.types.display(&ty), self.types.display(&other_ty));
            let cause = self.report_error(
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
            Err(Stop::Failed(cause))
        } else {
            Ok(ty)
        }
    }

    fn join_exits(
        &mut self,
        node: Node<'a>,
        exits: HashMap<Slot<'a>, Agreement<'a>>,
        count: usize,
        rejected: &HashMap<Slot<'a>, Failure>,
    ) {
        let mut agreement: Vec<_> = exits.into_iter().collect();
        agreement.sort_unstable_by_key(|((_, name), result)| {
            (
                result.first.origin.map(|origin| origin.range().start),
                *name,
            )
        });
        for ((scope, name), mut result) in agreement {
            if rejected.contains_key(&(scope, name)) {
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
                let cause = self.join_error(node, name, &result.first, &other, "exit");
                result.first.state = TypeState::Failed(cause);
            } else if !result.waiting.is_empty() {
                let inputs: Vec<_> = std::iter::once(&result.first)
                    .chain(&result.waiting)
                    .filter_map(|binding| match binding.state.resolve(&self.inference) {
                        TypeState::Open(pending) => Some(pending),
                        _ => None,
                    })
                    .collect();
                if inputs.is_empty() {
                    result.first.state = TypeState::checked(self.exit_type(
                        node,
                        name,
                        &result.first,
                        &result.waiting,
                    ));
                } else {
                    let first = result.first.clone();
                    let pending = self.defer(inputs, move |body| {
                        body.exit_type(node, name, &first, &result.waiting)
                    });
                    result.first.state = TypeState::Open(pending);
                }
            }
            self.before_change(scope, name);
            self.scopes[scope].insert(name, result.first);
        }
    }

    fn exit_type(
        &mut self,
        node: Node<'a>,
        name: &str,
        first: &Binding<'a>,
        others: &[Binding<'a>],
    ) -> CheckResult {
        let ty = first.state.resolve(&self.inference).answer()?;
        if let Some(other) = others
            .iter()
            .find(|other| types_disagree(&self.inference, first, other))
        {
            let cause = self.join_error(node, name, first, other, "exit");
            return Err(Stop::Failed(cause));
        }
        Ok(ty)
    }

    fn join_error(
        &mut self,
        node: Node<'a>,
        name: &str,
        a: &Binding<'a>,
        b: &Binding<'a>,
        edge: &str,
    ) -> Failure {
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
                let TypeState::Known(ty) = binding.state.resolve(&self.inference) else {
                    return None;
                };
                let origin = binding.type_origin.or(binding.origin)?;
                Some((origin.range(), ty))
            })
            .collect::<Vec<_>>();
        origins.sort_by_key(|(place, _)| place.start);
        for (place, ty) in origins {
            let displayed;
            let spelling = if ty == ValueType::I64 {
                "int"
            } else {
                displayed = self.types.display(&ty);
                &displayed
            };
            error = error.with_related(
                format!("{spelling} on this path"),
                Span::new(self.source, place),
            );
        }
        self.report_error(error)
    }
}

fn compare_path<'a>(
    inference: &Inference<'a, '_>,
    agreement: &mut Agreement<'a>,
    incoming: Binding<'a>,
) {
    agreement.paths += 1;
    let callable = agreement
        .first
        .callable
        .filter(|_| agreement.first.callable == incoming.callable);
    if types_disagree(inference, &agreement.first, &incoming) {
        agreement.conflict.get_or_insert(incoming);
    } else if waits_for_path_types(inference, &agreement.first, &incoming) {
        agreement.waiting.push(incoming);
    } else if !matches!(
        agreement.first.state.resolve(inference),
        TypeState::Known(_)
    ) && matches!(incoming.state.resolve(inference), TypeState::Known(_))
    {
        agreement.first = incoming;
    }
    agreement.first.callable = callable;
}

fn types_disagree(inference: &Inference<'_, '_>, a: &Binding<'_>, b: &Binding<'_>) -> bool {
    matches!(
        (a.state.resolve(inference), b.state.resolve(inference)),
        (TypeState::Known(a), TypeState::Known(b)) if !inference.same_known_type(a, b)
    )
}

fn waits_for_path_types(inference: &Inference<'_, '_>, a: &Binding<'_>, b: &Binding<'_>) -> bool {
    use TypeState::{Known, Open};
    match (a.state.resolve(inference), b.state.resolve(inference)) {
        (Open(first), Open(last)) => first != last,
        (Open(_), Known(_)) | (Known(_), Open(_)) => true,
        _ => false,
    }
}

fn back_edge(site: Node<'_>) -> &'static str {
    if site.kind() == NodeKind::Continue {
        "continue back edge"
    } else {
        "fallthrough back edge"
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
