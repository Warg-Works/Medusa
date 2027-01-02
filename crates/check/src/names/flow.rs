//! Build source-located control flow during the type walk.

use super::{
    Body,
    access::{Access, Contract, Effects, Note, ValueReference, handover::Handover},
    child,
    context::function_values,
    declaration_name, nodes,
    readiness::{Dependency, Readiness},
    tokens,
};
use crate::{
    Recorded, Undecided, has_syntax_error,
    inference::{Inference, Pending},
    states::{Failure, Site, States, TypeState},
    types::{Table, TypeNames, ValueType},
};
use report::{Diagnostic, Span};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};
use syntax::{Node, NodeKind};

pub(super) type BlockId = usize;

/// A block's successors or the reason control leaves it.
pub(super) enum Exit {
    Jump(BlockId),
    Branch {
        yes: BlockId,
        no: BlockId,
        condition: Option<BranchSite>,
    },
    #[allow(dead_code)]
    Return(Range<u32>),
    #[allow(dead_code)]
    Stop(Range<u32>),
    Fallthrough,
}

/// A choice made by a test or by a loop that can finish without another pass.
pub(super) enum BranchSite {
    Test(Range<u32>),
    Loop(Range<u32>),
}

/// An operation recorded in evaluation order, with its source and binding identity.
#[allow(dead_code)]
pub(super) struct Operation {
    block: BlockId,
    source: Range<u32>,
    binding: Option<u32>,
    site: Option<Site>,
    ty: OperationType,
    kind: OperationKind,
}

/// A type drawn from the final state, or already selected by a guard's rule.
pub(super) enum OperationType {
    At(Site),
    Resolved(Option<ValueType>),
}

/// A recorded operation or a slot reserved for work at this graph position.
pub(super) enum GraphEntry {
    Recorded(Operation),
    Waiting(Pending),
    /// The closure value is made here; the body has independent control flow.
    Closure {
        block: BlockId,
        body: usize,
    },
    Leave(ScopeExit),
    Assignment(AssignmentMark),
    Uninitialized {
        block: BlockId,
        name: Range<u32>,
    },
    AfterPostfix {
        site: usize,
        block: BlockId,
    },
    /// This evaluation selects a place whose use comes after other operands.
    Select {
        site: usize,
        block: BlockId,
    },
    /// The delayed callable uses above this marker are alternatives, not a sequence.
    CallChoice {
        block: BlockId,
        accesses: usize,
        choices: usize,
    },
    Access {
        access: Access,
        block: BlockId,
        note: Option<Note>,
        store: bool,
        ty: Option<ValueType>,
        selection: Option<usize>,
    },
}

/// The type walk needs the address first; execution needs the value first.
pub(super) enum AssignmentMark {
    Address,
    Value,
    End,
}

/// An edge's cleanup point, before the flow leaves these bindings behind.
pub(super) struct ScopeExit {
    pub(super) block: BlockId,
    pub(super) range: Range<u32>,
    pub(super) bindings: Vec<Range<u32>>,
    pub(super) loops: Vec<u32>,
}

/// Operations whose types, uses or run-time checks matter to later analyses.
#[derive(Clone, Copy)]
pub(super) enum OperationKind {
    Evaluate,
    Declare,
    Assign,
    Retype,
    Write,
    Guard,
}

/// A detached component is checked for types but does not feed live joins.
struct Block {
    component: BlockId,
    reachable: bool,
    entered: bool,
    exit: Exit,
}

/// The retained graph of a checked body. It owns spans, not syntax borrows.
pub(crate) struct Graph {
    blocks: Vec<Block>,
    pub(super) operations: Vec<GraphEntry>,
    pub(super) inline: bool,
    /// Written with `=>`. M10 types these, so the enclosing function is left out.
    pub(super) short_closure: bool,
    pub(super) function: Option<u32>,
    pub(super) constant: Option<u32>,
    pub(super) dictionary_replacements: HashSet<Range<u32>>,
    pub(super) readiness: Readiness,
    pub(super) denied: Vec<Diagnostic>,
    pub(super) parameters: Vec<Contract>,
    pub(super) handovers: Vec<Handover>,
    pub(super) used_functions: Vec<FunctionUse>,
    pub(super) remainders: HashMap<u32, (Range<u32>, String)>,
    captures: Vec<Access>,
    runtime_jumps: Vec<(BlockId, BlockId)>,
    pub(super) back_edges: HashSet<BlockId>,
}

/// An occurrence of a declared function as a value, with its written callable type.
pub(super) struct FunctionUse {
    pub(super) at: Range<u32>,
    pub(super) declaration: u32,
    pub(super) ty: Arc<str>,
}

impl Graph {
    pub(super) fn has_operations(&self) -> bool {
        !self.operations.is_empty()
    }

    fn visit(
        bodies: &[(Range<u32>, Self)],
        mut visit: impl FnMut(&GraphEntry, Option<&Range<u32>>),
    ) {
        for (_, root) in bodies.iter().filter(|(_, graph)| !graph.inline) {
            let mut frames = vec![(root.operations.iter(), None)];
            while let Some((entries, closure)) = frames.last_mut() {
                match entries.next() {
                    Some(GraphEntry::Closure { body, .. }) => {
                        let (range, graph) = &bodies[*body];
                        frames.push((graph.operations.iter(), Some(range)));
                    }
                    Some(entry) => visit(entry, *closure),
                    None => {
                        frames.pop();
                    }
                }
            }
        }
    }

    pub(crate) fn recorded(bodies: &[(Range<u32>, Self)], types: &Table) -> Vec<Recorded> {
        let mut recorded = Vec::new();
        Self::visit(bodies, |entry, _| {
            let GraphEntry::Recorded(operation) = entry else {
                return;
            };
            let OperationType::Resolved(ty) = operation.ty else {
                return;
            };
            recorded.push(Recorded {
                range: operation.source.clone(),
                kind: match operation.kind {
                    OperationKind::Evaluate => "evaluate",
                    OperationKind::Declare => "declare",
                    OperationKind::Assign => "assign",
                    OperationKind::Retype => "retype",
                    OperationKind::Write => "write",
                    OperationKind::Guard => "guard",
                },
                id: ty.map(|ty| types.canonical(ty)),
                ty: ty.map(|ty| types.display(ty).to_string()),
            });
        });
        recorded
    }

    pub(crate) fn accesses(bodies: &[(Range<u32>, Self)]) -> Vec<Access> {
        let mut accesses = Vec::new();
        Self::visit(bodies, |entry, closure| {
            if let GraphEntry::Access { access, .. } = entry
                && closure.is_none_or(|range| range.contains(&access.variable.start))
            {
                accesses.push(access.clone());
            }
        });
        accesses
    }

    pub(super) fn attach_accesses(
        &mut self,
        effects: &mut Effects,
        source: &str,
        body: &Range<u32>,
    ) {
        let entries = self.runtime_order();
        let mut reachable_selections = HashSet::new();
        let mut reachable_arguments = HashSet::new();
        for entry in entries {
            let mut unpacked = None;
            let mut selected = None;
            let mut select = None;
            let mut call_choices = None;
            let attached = match &entry {
                GraphEntry::Recorded(op) => {
                    if matches!(op.kind, OperationKind::Declare)
                        && self.reachable(op.block)
                        && effects.match_owners.remove(&op.source.start)
                    {
                        self.readiness.leave_out(Undecided {
                            range: op.source.clone(),
                            module: "M6",
                        });
                    }
                    let id = match op.site {
                        Some(Site::Expression(id)) => Some(id),
                        _ => None,
                    };
                    if let Some(wait) = id.and_then(|id| effects.waiting_takes.remove(&id))
                        && self.reachable(op.block)
                    {
                        self.readiness.leave_out(wait);
                    }
                    let denial_site = id.or_else(|| {
                        matches!(op.kind, OperationKind::Assign | OperationKind::Retype)
                            .then(|| effects.denied_bindings.remove(&op.source.start))
                            .flatten()
                    });
                    if let Some(id) = denial_site {
                        self.attach_denial(effects, id, op.block);
                        if let Some(sources) = effects.change_sources.remove(&id)
                            && self.inline
                            && self.reachable(op.block)
                            && sources.iter().any(|name| !body.contains(name))
                        {
                            // The access is to a lent local, but it changes storage outside this closure.
                            self.readiness.leave_out(Undecided {
                                range: op.source.clone(),
                                module: "M10",
                            });
                        }
                    }
                    let found = match op.kind {
                        OperationKind::Evaluate => {
                            if let Some(reference) =
                                id.and_then(|site| effects.value_references.remove(&site))
                                && self.reachable(op.block)
                            {
                                let callee = match reference {
                                    ValueReference::Constant(declaration) => declaration,
                                    ValueReference::Function { declaration, ty } => {
                                        self.used_functions.push(FunctionUse {
                                            at: op.source.clone(),
                                            declaration,
                                            ty,
                                        });
                                        declaration
                                    }
                                };
                                self.readiness.calls.push(Dependency {
                                    callee,
                                    argument: op.source.clone(),
                                });
                            }
                            if let Some(site) = id
                                && effects.handover_sites.remove(&site)
                                && self.reachable(op.block)
                            {
                                reachable_arguments.insert(site);
                            }
                            if let Some(site) = id
                                && effects.selections.remove(&site)
                                && self.reachable(op.block)
                            {
                                reachable_selections.insert(site);
                                select = Some(GraphEntry::Select {
                                    site,
                                    block: op.block,
                                });
                            }
                            unpacked = id
                                .and_then(|id| effects.unpacked.remove(&id))
                                .map(|parts| (parts, op.block));
                            id.and_then(|id| effects.values.remove(&id))
                                .map(|access| (access, false))
                        }
                        OperationKind::Write => {
                            let write = id.and_then(|id| effects.writes.remove(&id));
                            if write.is_none()
                                && self.reachable(op.block)
                                && op.binding.is_some()
                                && matches!(op.ty, OperationType::Resolved(Some(_)))
                            {
                                debug_assert!(false, "typed write has no access: {:?}", op.source);
                                self.readiness.leave_out(Undecided {
                                    range: op.source.clone(),
                                    module: "M4",
                                });
                            }
                            write
                        }
                        OperationKind::Declare
                            if !effects.initialized.contains(&op.source.start) =>
                        {
                            None
                        }
                        OperationKind::Assign | OperationKind::Declare | OperationKind::Retype => {
                            let range = op.source.clone();
                            op.binding.and_then(|start| {
                                let end = start + (range.end - range.start);
                                let name = source.get(start as usize..end as usize)?;
                                Some((
                                    Access {
                                        range,
                                        variable: start..end,
                                        place: name.to_owned(),
                                        kind: "assign",
                                    },
                                    true,
                                ))
                            })
                        }
                        OperationKind::Guard => None,
                    };
                    let ty = match op.ty {
                        OperationType::Resolved(ty)
                            if matches!(op.kind, OperationKind::Write)
                                || !op
                                    .binding
                                    .is_some_and(|binding| effects.lent.contains(&binding)) =>
                        {
                            ty
                        }
                        _ => None,
                    };
                    found.map(|(access, store)| (access, op.block, store, ty, id))
                }
                GraphEntry::AfterPostfix { site, block } => {
                    call_choices = effects.call_choices.remove(site);
                    selected = effects
                        .selected_postfix
                        .remove(site)
                        .map(|arms| (arms, *block));
                    if let Some(dependencies) = effects.dependencies.remove(site)
                        && self.reachable(*block)
                    {
                        self.readiness
                            .calls
                            .extend(dependencies.into_iter().filter_map(|(at, dependency)| {
                                reachable_arguments.contains(&at).then_some(dependency)
                            }));
                    }
                    if let Some(handovers) = effects.handovers.remove(site)
                        && self.reachable(*block)
                    {
                        self.handovers.extend(
                            handovers
                                .into_iter()
                                .filter(|call| reachable_arguments.contains(&call.site)),
                        );
                    }
                    effects
                        .postfix
                        .remove(site)
                        .map(|access| (access, *block, false, None, Some(*site)))
                }
                GraphEntry::Leave(exit) => {
                    for at in &exit.loops {
                        if let Some(rest) = effects.remainders.remove(at) {
                            self.remainders.insert(*at, rest);
                        }
                    }
                    None
                }
                _ => None,
            };
            self.operations.push(entry);
            self.operations.extend(select);
            if let Some((access, block, store, ty, site)) = attached {
                if store && effects.dictionary_replacements.remove(&access.range) {
                    self.dictionary_replacements.insert(access.range.clone());
                }
                let note = site.and_then(|site| effects.notes.remove(&site));
                self.operations.push(GraphEntry::Access {
                    access,
                    block,
                    note,
                    store,
                    ty,
                    selection: None,
                });
            }
            if let Some((parts, block)) = unpacked {
                let all_moved = parts.iter().all(|part| part.kind == "move");
                let count = parts.len();
                self.operations
                    .extend(parts.into_iter().map(|access| GraphEntry::Access {
                        access,
                        block,
                        store: false,
                        ty: None,
                        note: all_moved.then_some(Note::UnpackWhole(count)),
                        selection: None,
                    }));
            }
            if let Some((arms, block)) = selected {
                let first = self.operations.len();
                self.operations
                    .extend(arms.into_iter().filter_map(|(site, access)| {
                        reachable_selections
                            .contains(&site)
                            .then(|| GraphEntry::Access {
                                note: effects.notes.remove(&site),
                                access,
                                block,
                                store: false,
                                ty: None,
                                selection: Some(site),
                            })
                    }));
                if let Some(leaves) = call_choices {
                    self.operations.push(GraphEntry::CallChoice {
                        block,
                        accesses: self.operations.len() - first,
                        choices: leaves
                            .iter()
                            .filter(|site| reachable_selections.contains(site))
                            .count(),
                    });
                }
            }
        }
    }

    fn attach_denial(&mut self, effects: &mut Effects, site: usize, block: BlockId) {
        if self.reachable(block)
            && let Some(errors) = effects.denied.remove(&site)
        {
            self.denied.extend(errors);
        }
    }

    fn runtime_order(&mut self) -> Vec<GraphEntry> {
        for (from, to) in self.runtime_jumps.drain(..) {
            self.blocks[from].exit = Exit::Jump(to);
        }
        let mut frames = Vec::new();
        let mut ordered = Vec::with_capacity(self.operations.len());
        for entry in std::mem::take(&mut self.operations) {
            match entry {
                GraphEntry::Assignment(AssignmentMark::Address) => {
                    frames.push((ordered.len(), Vec::new()));
                }
                GraphEntry::Assignment(AssignmentMark::Value) => {
                    let (start, address) = frames.last_mut().expect("start of assignment");
                    *address = ordered.split_off(*start);
                }
                GraphEntry::Assignment(AssignmentMark::End) => {
                    let (_, address) = frames.pop().expect("assignment with an address");
                    ordered.extend(address);
                }
                entry => ordered.push(entry),
            }
        }
        ordered
    }

    pub(super) fn capture_reads(&mut self, range: &Range<u32>, prior: &[(Range<u32>, Self)]) {
        if !self.inline
            && !self
                .operations
                .iter()
                .any(|entry| matches!(entry, GraphEntry::Closure { .. }))
        {
            return;
        }
        let mut seen = HashSet::new();
        for entry in std::mem::take(&mut self.operations) {
            let closure = if let GraphEntry::Closure { block, body } = &entry
                && self.reachable(*block)
            {
                Some((*block, &prior[*body].1))
            } else {
                None
            };
            if self.inline
                && let GraphEntry::Access { access, block, .. } = &entry
                && self.reachable(*block)
                && !range.contains(&access.variable.start)
            {
                if matches!(access.kind, "move" | "change" | "assign") {
                    self.readiness.leave_out(Undecided {
                        range: access.range.clone(),
                        module: "M10",
                    });
                }
                if seen.insert((access.variable.start, access.projection().to_owned())) {
                    let mut read = access.clone();
                    read.kind = "read";
                    self.captures.push(read);
                }
            }
            if let Some((block, closure)) = closure {
                if let Some(reason) = &closure.readiness.reason {
                    self.readiness.leave_out(reason.clone());
                }
                self.readiness
                    .calls
                    .extend(closure.readiness.calls.iter().cloned());
                for access in &closure.captures {
                    if self.inline
                        && !range.contains(&access.variable.start)
                        && seen.insert((access.variable.start, access.projection().to_owned()))
                    {
                        self.captures.push(access.clone());
                    }
                    self.operations.push(GraphEntry::Access {
                        access: access.clone(),
                        block,
                        note: None,
                        store: false,
                        ty: None,
                        selection: None,
                    });
                }
            }
            self.operations.push(entry);
        }
    }

    pub(super) fn new() -> Self {
        Self {
            blocks: vec![Block {
                component: 0,
                reachable: true,
                entered: true,
                exit: Exit::Fallthrough,
            }],
            operations: Vec::new(),
            inline: false,
            short_closure: false,
            function: None,
            constant: None,
            dictionary_replacements: HashSet::new(),
            readiness: Readiness::default(),
            denied: Vec::new(),
            parameters: Vec::new(),
            handovers: Vec::new(),
            used_functions: Vec::new(),
            remainders: HashMap::new(),
            captures: Vec::new(),
            runtime_jumps: Vec::new(),
            back_edges: HashSet::new(),
        }
    }

    pub(super) fn exits(&self) -> impl ExactSizeIterator<Item = &Exit> {
        self.blocks.iter().map(|block| &block.exit)
    }

    pub(super) fn storage_types(&self) -> impl Iterator<Item = ValueType> + '_ {
        self.operations.iter().filter_map(|entry| match entry {
            GraphEntry::Recorded(Operation {
                kind:
                    OperationKind::Declare
                    | OperationKind::Assign
                    | OperationKind::Retype
                    | OperationKind::Write,
                ty: OperationType::Resolved(ty),
                ..
            }) => *ty,
            _ => None,
        })
    }

    fn block(&mut self, component: BlockId, entered: bool) -> BlockId {
        let id = self.blocks.len();
        self.blocks.push(Block {
            component,
            reachable: false,
            entered,
            exit: Exit::Fallthrough,
        });
        id
    }

    pub(super) fn detached(&mut self) -> BlockId {
        self.block(self.blocks.len(), true)
    }

    pub(super) fn target(&mut self, origin: BlockId) -> BlockId {
        self.block(self.blocks[origin].component, false)
    }

    pub(super) fn after(&self, target: BlockId) -> Option<BlockId> {
        self.blocks[target].entered.then_some(target)
    }

    pub(super) fn reachable(&self, block: BlockId) -> bool {
        self.blocks[block].reachable
    }

    fn incoming(&mut self, from: BlockId, to: BlockId) -> bool {
        if self.blocks[from].component != self.blocks[to].component {
            return false;
        }
        let reachable = self.reachable(from);
        let block = &mut self.blocks[to];
        block.reachable |= reachable;
        block.entered = true;
        true
    }

    pub(super) fn jump(&mut self, from: BlockId, to: BlockId) -> bool {
        let accepted = self.incoming(from, to);
        self.blocks[from].exit = Exit::Jump(to);
        accepted
    }

    pub(super) fn jump_back(&mut self, from: BlockId, to: BlockId) -> bool {
        self.back_edges.insert(from);
        self.jump(from, to)
    }

    pub(super) fn runtime_jump(&mut self, from: BlockId, to: BlockId) {
        self.runtime_jumps.push((from, to));
    }

    pub(super) fn branch(
        &mut self,
        from: Option<BlockId>,
        truth: Option<bool>,
        condition: Option<Node<'_>>,
    ) -> (Option<BlockId>, Option<BlockId>) {
        self.split(
            from,
            truth,
            condition.map(|node| BranchSite::Test(node.range())),
        )
    }

    pub(super) fn loop_branch(
        &mut self,
        from: Option<BlockId>,
        truth: Option<bool>,
        condition: Option<Node<'_>>,
    ) -> (Option<BlockId>, Option<BlockId>) {
        self.split(
            from,
            truth,
            condition.map(|node| BranchSite::Loop(node.range())),
        )
    }

    fn split(
        &mut self,
        from: Option<BlockId>,
        truth: Option<bool>,
        condition: Option<BranchSite>,
    ) -> (Option<BlockId>, Option<BlockId>) {
        let Some(from) = from else {
            return (None, None);
        };
        if let Some(truth) = truth {
            let target = self.target(from);
            self.jump(from, target);
            return if truth {
                (Some(target), None)
            } else {
                (None, Some(target))
            };
        }
        let yes = self.target(from);
        let no = self.target(from);
        self.incoming(from, yes);
        self.incoming(from, no);
        self.blocks[from].exit = Exit::Branch { yes, no, condition };
        (Some(yes), Some(no))
    }

    pub(super) fn stop(&mut self, block: BlockId, node: Node<'_>) {
        self.blocks[block].exit = Exit::Stop(node.range());
    }

    pub(super) fn returned(&mut self, block: BlockId, node: Node<'_>) {
        self.blocks[block].exit = Exit::Return(node.range());
    }

    fn finish(
        &mut self,
        late: &mut HashMap<Pending, Vec<GraphEntry>>,
        states: &States,
        inference: &Inference<'_, '_>,
        types: &TypeNames<'_>,
    ) {
        let mut frames = vec![std::mem::take(&mut self.operations).into_iter()];
        while let Some(entries) = frames.last_mut() {
            match entries.next() {
                Some(GraphEntry::Recorded(mut operation)) => {
                    if let OperationType::At(site) = operation.ty {
                        let ty = match states.value(site).final_state(inference) {
                            TypeState::Known(ty) if !types.has_open_part(ty) => Some(ty),
                            TypeState::Never => Some(ValueType::NEVER),
                            TypeState::NoValue | TypeState::Missing
                                if matches!(operation.kind, OperationKind::Evaluate) =>
                            {
                                continue;
                            }
                            _ => None,
                        };
                        operation.ty = OperationType::Resolved(ty);
                    }
                    self.operations.push(GraphEntry::Recorded(operation));
                }
                Some(GraphEntry::Waiting(slot)) => {
                    if let Some(entries) = late.remove(&slot) {
                        frames.push(entries.into_iter());
                    }
                }
                Some(
                    entry @ (GraphEntry::Closure { .. }
                    | GraphEntry::Leave(_)
                    | GraphEntry::Assignment(_)
                    | GraphEntry::Uninitialized { .. }
                    | GraphEntry::AfterPostfix { .. }
                    | GraphEntry::Select { .. }
                    | GraphEntry::CallChoice { .. }
                    | GraphEntry::Access { .. }),
                ) => {
                    self.operations.push(entry);
                }
                None => {
                    frames.pop();
                }
            }
        }
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn check_loop_jump(&mut self, node: Node<'a>) {
        if self.loop_index(self.first_join).is_some() || has_syntax_error(node, self.syntax_errors)
        {
            return;
        }
        if let Some(keyword) = tokens(node).next() {
            self.checked.diagnostics.push(
                Diagnostic::error(
                    "M2027",
                    format!("{} requires a loop in this body", keyword.text()),
                )
                .at(Span::new(self.source, keyword.range())),
            );
        }
    }

    pub(super) fn finish_edge(
        &mut self,
        node: Node<'a>,
        function: Option<Node<'a>>,
        block: BlockId,
    ) -> Option<BlockId> {
        use NodeKind::*;
        match node.kind() {
            Return => {
                if self.graph.reachable(block)
                    && let Some(function) = function
                {
                    self.check_return(function, node, nodes(node).next(), false);
                }
                let loops = self.leaving_iterators(self.first_join);
                self.leave_scopes_with_loops(block, node.range(), self.first_scope, loops);
                self.graph.returned(block, node);
                None
            }
            Break | Continue => {
                if let Some(index) = self.loop_index(self.first_join) {
                    let loops = if node.kind() == Break {
                        self.leaving_iterators(index)
                    } else {
                        Vec::new()
                    };
                    self.leave_scopes_with_loops(
                        block,
                        node.range(),
                        self.loop_scope_depth(index),
                        loops,
                    );
                    self.save_loop_edge(index, node, block);
                } else {
                    self.graph.stop(block, node);
                }
                None
            }
            Chain if self.always_traps(node) => {
                self.graph.stop(block, node);
                None
            }
            Function if self.graph.reachable(block) => {
                if let Some(expression) = function_values(node).1 {
                    self.check_return(node, expression, Some(expression), false);
                    self.graph.returned(block, expression);
                } else if let Some(suite) = child(node, Suite) {
                    self.check_return(node, suite, None, true);
                }
                Some(block)
            }
            _ => Some(block),
        }
    }

    pub(super) fn operation(
        &mut self,
        kind: OperationKind,
        source: Range<u32>,
        binding: Option<u32>,
        ty: OperationType,
    ) {
        let operation = Operation {
            block: self.block,
            source,
            binding,
            site: if let OperationType::At(site) = ty {
                Some(site)
            } else {
                None
            },
            ty,
            kind,
        };
        self.graph_entry(GraphEntry::Recorded(operation));
    }

    pub(super) fn graph_entry(&mut self, entry: GraphEntry) {
        match self.late_slot {
            Some(slot) => self.late_operations.entry(slot).or_default().push(entry),
            None => self.graph.operations.push(entry),
        }
    }

    pub(super) fn initialize_iteration(&mut self, block: BlockId) {
        let scope = self.scopes.last().expect("for scope");
        let mut names: Vec<_> = scope
            .values()
            .filter_map(|binding| binding.origin)
            .collect();
        names.sort_unstable_by_key(|name| name.range().start);
        self.block = block;
        for name in names {
            let range = name.range();
            self.operation(
                OperationKind::Assign,
                range.clone(),
                Some(range.start),
                OperationType::At(Site::Binding(range.start)),
            );
        }
    }

    pub(super) fn leave_scopes(&mut self, block: BlockId, range: Range<u32>, depth: usize) {
        self.leave_scopes_with_loops(block, range, depth, Vec::new());
    }

    fn leave_scopes_with_loops(
        &mut self,
        block: BlockId,
        range: Range<u32>,
        depth: usize,
        loops: Vec<u32>,
    ) {
        let mut bindings: Vec<_> = self.scopes[depth..]
            .iter()
            .flat_map(|scope| scope.values())
            .filter(|binding| binding.kind != super::BindingKind::TypeParameter)
            .filter_map(|binding| Some(binding.origin?.range()))
            .collect();
        bindings.sort_unstable_by_key(|name| name.start);
        self.graph_entry(GraphEntry::Leave(ScopeExit {
            block,
            range,
            bindings,
            loops,
        }));
    }

    pub(super) fn evaluate(&mut self, node: Node<'_>, binding: Option<u32>) {
        let site = self
            .literals
            .site(node)
            .unwrap_or(Site::Expression(node.id()));
        self.operation(
            OperationKind::Evaluate,
            node.range(),
            binding,
            OperationType::At(site),
        );
    }

    pub(super) fn publish_late_operations(&mut self, first: usize) {
        for (_, graph) in &mut self.checked.bodies[first..] {
            graph.finish(
                &mut self.late_operations,
                &self.states,
                &self.inference,
                self.types,
            );
        }
    }

    pub(super) fn guard_operation(&mut self, source: Range<u32>, ty: ValueType) {
        if self.types.has_open_part(ty) {
            return;
        }
        self.operation(
            OperationKind::Guard,
            source,
            None,
            OperationType::Resolved(Some(ty)),
        );
    }

    pub(super) fn check_return(
        &mut self,
        function: Node<'a>,
        node: Node<'a>,
        value: Option<Node<'a>>,
        fell_through: bool,
    ) {
        if has_syntax_error(node, self.syntax_errors)
            || value.is_some_and(|value| self.has_failure(value))
        {
            return;
        }
        let name = declaration_name(function);
        let (annotation, _) = function_values(function);
        let contract = if super::context::damaged_result(function, annotation, self.syntax_errors) {
            Err(Failure::Syntax)
        } else if let Some(node) = annotation {
            (!self.has_failure(node)
                && self
                    .types
                    .known_annotation(node, |name| self.local(name).is_some()))
            .then(|| self.types.annotation(node))
            .flatten()
            .ok_or_else(|| self.failure(node).unwrap_or(Failure::Declaration))
        } else if name.is_some() {
            Ok(ValueType::UNIT)
        } else {
            return;
        };
        let expected = match contract {
            Ok(expected) => expected,
            Err(cause) => {
                if let Some(value) = value
                    && let TypeState::Open(input) = self.type_state(value)
                {
                    self.inference.abandon_anonymous_list(input, cause);
                }
                return;
            }
        };
        if let Some(input) = value
            .and_then(|value| self.contract_input(value, &expected, annotation.map(Node::range)))
        {
            self.defer_effect([input], move |body| {
                body.check_return(function, node, value, fell_through);
            });
            return;
        }
        let header = name.or_else(|| tokens(function).find(|token| token.text() == "fn"));
        let header = header.map_or_else(|| function.range(), |token| token.range());
        let description = name.map_or_else(
            || "Closure".to_owned(),
            |name| format!("Function {}", name.text()),
        );
        let declared = annotation.map_or("unit", Node::text);
        let signature = Span::new(
            self.source,
            annotation.map_or_else(|| header.clone(), |node| node.range()),
        );
        let actual = match value {
            Some(value) => self.type_for_contract(value, &expected),
            None => Some(ValueType::UNIT),
        };
        let Some(actual) = actual.filter(|actual| !self.types.same(*actual, expected)) else {
            return;
        };
        let place = if fell_through {
            header
        } else {
            value.map_or_else(
                || {
                    tokens(node)
                        .next()
                        .map_or_else(|| node.range(), |word| word.range())
                },
                |value| value.range(),
            )
        };
        let shown = value.map_or_else(
            || super::deferred::MessageType::at(actual, None),
            |value| self.message_type(value, actual),
        );
        self.type_message([shown], move |body, [actual]| {
            let message = if fell_through {
                format!("{description} can reach its end without returning {declared}")
            } else {
                format!(
                    "{description} returns {}, expected {declared}",
                    body.types.display(&actual)
                )
            };
            let error = Diagnostic::error("M2026", message)
                .at(Span::new(body.source, place))
                .with_related("Result declared here", signature);
            body.report_with_default(error, value, &actual, declared, declared);
        });
    }
}
