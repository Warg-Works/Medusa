//! Find uses of moved bindings after their control-flow states have settled.

use super::{
    access::{Access, Note},
    flow::{BlockId, Exit, Graph, GraphEntry},
};
use crate::Checked;
use report::{Diagnostic, Source, Span};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, VecDeque},
    ops::Range,
    sync::Arc,
};

pub(super) fn check(source: &Arc<Source>, checked: &mut Checked) {
    let mut diagnostics = Vec::new();
    let mut bodies: Vec<_> = checked
        .bodies
        .iter()
        .enumerate()
        .filter_map(|(index, (_, body))| (body.function.is_some()).then_some(index))
        .collect();
    while let Some(index) = bodies.pop() {
        let graph = &checked.bodies[index].1;
        if graph.readiness.type_error || graph.readiness.reason.is_some() {
            continue;
        }
        bodies.extend(graph.operations.iter().filter_map(|entry| match entry {
            GraphEntry::Closure { body, .. } => Some(*body),
            _ => None,
        }));
        if let Some(mut moves) = Moves::new(graph) {
            moves.solve();
            moves.report(source, &mut diagnostics);
        }
    }
    diagnostics.sort_by_key(|error| error.span.as_ref().map(|span| span.start));
    checked.diagnostics.extend(diagnostics);
}

/// Dense sets of possible live bindings and possible last moves.
#[derive(Clone, PartialEq, Eq)]
struct State {
    live: Vec<u64>,
    gone: Vec<u64>,
}

impl State {
    fn entry(bindings: usize, moves: usize) -> Self {
        Self {
            live: vec![u64::MAX; bindings.div_ceil(64)],
            gone: vec![0; moves.div_ceil(64)],
        }
    }

    fn merge(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (word, other) in self
            .live
            .iter_mut()
            .chain(&mut self.gone)
            .zip(other.live.iter().chain(&other.gone))
        {
            changed |= *word | *other != *word;
            *word |= other;
        }
        changed
    }
}

fn contains(bits: &[u64], id: usize) -> bool {
    bits[id / 64] & (1 << (id % 64)) != 0
}

fn set(bits: &mut [u64], id: usize, on: bool) {
    let mask = 1 << (id % 64);
    if on {
        bits[id / 64] |= mask;
    } else {
        bits[id / 64] &= !mask;
    }
}

/// The storage effect at one position in a block, with the order used for messages.
struct Event<'a> {
    binding: usize,
    order: usize,
    action: Action<'a>,
}

enum Action<'a> {
    Reset,
    Use(&'a Access, Option<&'a Note>, Option<usize>),
}

/// An incoming edge, with the reason it was taken when that has source text.
#[derive(Clone, Copy)]
struct Incoming<'a> {
    from: BlockId,
    branch: Option<(&'a Range<u32>, bool)>,
}

/// Block-local events and the states of exactly those blocks the entry can reach.
struct Moves<'a> {
    exits: Vec<&'a Exit>,
    incoming: Vec<Vec<Incoming<'a>>>,
    events: Vec<Vec<Event<'a>>>,
    origins: Vec<Range<usize>>,
    places: Vec<Range<u32>>,
    entries: Vec<Option<State>>,
    back_edges: &'a std::collections::HashSet<BlockId>,
}

impl<'a> Moves<'a> {
    fn new(graph: &'a Graph) -> Option<Self> {
        let mut ids = HashMap::new();
        let mut counts = Vec::new();
        let mut places = Vec::new();
        for entry in &graph.operations {
            if let GraphEntry::Access { access, .. } = entry
                && access.kind == "move"
                && whole(access)
            {
                let id = *ids.entry(access.variable.start).or_insert_with(|| {
                    places.push(access.variable.clone());
                    counts.push(0);
                    counts.len() - 1
                });
                counts[id] += 1;
            }
        }
        if counts.is_empty() {
            return None;
        }
        let mut next = 0;
        let origins: Vec<_> = counts
            .into_iter()
            .map(|count| {
                let start = next;
                next += count;
                start..next
            })
            .collect();
        let mut next: Vec<_> = origins.iter().map(|range| range.start).collect();
        let exits: Vec<_> = graph.exits().collect();
        let mut events: Vec<_> = (0..exits.len()).map(|_| Vec::new()).collect();
        for (order, entry) in graph.operations.iter().enumerate() {
            match entry {
                GraphEntry::Access {
                    access,
                    block,
                    note,
                } => {
                    let Some(&binding) = ids.get(&access.variable.start) else {
                        continue;
                    };
                    let action = if access.kind == "assign" && whole(access) {
                        Action::Reset
                    } else {
                        let origin = (access.kind == "move" && whole(access)).then(|| {
                            let origin = next[binding];
                            next[binding] += 1;
                            origin
                        });
                        Action::Use(access, note.as_ref(), origin)
                    };
                    events[*block].push(Event {
                        binding,
                        order,
                        action,
                    });
                }
                GraphEntry::Leave(exit) => {
                    for place in &exit.bindings {
                        if let Some(&binding) = ids.get(&place.start) {
                            events[exit.block].push(Event {
                                binding,
                                order,
                                action: Action::Reset,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        let mut incoming = vec![Vec::new(); exits.len()];
        for (from, exit) in exits.iter().enumerate() {
            for (to, branch) in edges(exit) {
                incoming[to].push(Incoming { from, branch });
            }
        }
        let entries = vec![None; exits.len()];
        Some(Self {
            exits,
            incoming,
            events,
            origins,
            places,
            entries,
            back_edges: &graph.back_edges,
        })
    }

    fn apply(&self, event: &Event<'_>, state: &mut State) {
        let id = event.binding;
        match event.action {
            Action::Reset => {
                set(&mut state.live, id, true);
                for origin in self.origins[id].clone() {
                    set(&mut state.gone, origin, false);
                }
            }
            Action::Use(_, _, Some(origin)) if contains(&state.live, id) => {
                set(&mut state.live, id, false);
                // A path on which the place was already gone keeps its original move.
                set(&mut state.gone, origin, true);
            }
            Action::Use(..) => {}
        }
    }

    fn solve(&mut self) {
        let mut finish = Vec::new();
        let mut seen = vec![false; self.exits.len()];
        let mut visit = vec![(0, false)];
        while let Some((block, leaving)) = visit.pop() {
            if leaving {
                finish.push(block);
            } else if !std::mem::replace(&mut seen[block], true) {
                visit.push((block, true));
                visit.extend(edges(self.exits[block]).map(|(to, _)| (to, false)));
            }
        }
        let mut rank = vec![0; self.exits.len()];
        for (order, &block) in finish.iter().rev().enumerate() {
            rank[block] = order;
        }
        let mut work = BinaryHeap::from([Reverse((0, 0))]);
        let mut queued = vec![false; self.exits.len()];
        let count = self.origins.last().map_or(0, |range| range.end);
        self.entries[0] = Some(State::entry(self.origins.len(), count));
        while let Some(Reverse((_, block))) = work.pop() {
            queued[block] = false;
            let mut out = self.entries[block].as_ref().expect("reached block").clone();
            for event in &self.events[block] {
                self.apply(event, &mut out);
            }
            for (to, _) in edges(self.exits[block]) {
                let changed = if let Some(entry) = &mut self.entries[to] {
                    entry.merge(&out)
                } else {
                    self.entries[to] = Some(out.clone());
                    true
                };
                if changed && !std::mem::replace(&mut queued[to], true) {
                    work.push(Reverse((rank[to], to)));
                }
            }
        }
    }

    fn report(&self, source: &Arc<Source>, diagnostics: &mut Vec<Diagnostic>) {
        let mut uses = Vec::new();
        let mut active = vec![false; self.origins.last().map_or(0, |range| range.end)];
        for (block, entry) in self.entries.iter().enumerate() {
            let Some(mut state) = entry.clone() else {
                continue;
            };
            for (at, event) in self.events[block].iter().enumerate() {
                if let Action::Use(.., origin) = event.action {
                    let live = contains(&state.live, event.binding);
                    let gone: Vec<_> = self.origins[event.binding]
                        .clone()
                        .filter(|&id| contains(&state.gone, id))
                        .collect();
                    if !gone.is_empty() {
                        uses.push((event.order, block, at, live, gone));
                    }
                    if let Some(id) = origin {
                        active[id] = live;
                    }
                }
                self.apply(event, &mut state);
            }
        }
        uses.sort_unstable_by_key(|&(order, ..)| order);
        let mut reported = vec![false; active.len()];
        for (_, block, at, maybe, mut gone) in uses {
            gone.retain(|&id| !std::mem::replace(&mut reported[id], true));
            if gone.is_empty() {
                continue;
            }
            let event = &self.events[block][at];
            let Action::Use(access, note, _) = event.action else {
                unreachable!()
            };
            let search = MoveSearch {
                binding: event.binding,
                origins: &gone,
                active: &active,
                maybe,
            };
            if let Some(witness) = self.witness(block, at, &search) {
                let name = spelling(source, &self.places[event.binding]);
                diagnostics.push(witness.diagnostic(source, access, note, name, maybe));
            }
        }
    }

    fn witness(&self, block: BlockId, at: usize, search: &MoveSearch<'_>) -> Option<Witness<'a>> {
        let mut seen = vec![false; self.exits.len()];
        let mut work = VecDeque::from([(block, at, false, None)]);
        'path: while let Some((block, before, earlier, branch)) = work.pop_front() {
            for event in self.events[block][..before]
                .iter()
                .rev()
                .filter(|event| event.binding == search.binding)
            {
                match event.action {
                    Action::Reset => continue 'path,
                    Action::Use(access, note, Some(id))
                        if search.active[id] && search.origins.binary_search(&id).is_ok() =>
                    {
                        return Some(Witness {
                            access,
                            note,
                            earlier,
                            branch: if search.maybe && !earlier {
                                branch.or_else(|| self.branch_into(block))
                            } else {
                                None
                            },
                        });
                    }
                    Action::Use(..) => {}
                }
            }
            for edge in &self.incoming[block] {
                if self.entries[edge.from].is_some()
                    && !std::mem::replace(&mut seen[edge.from], true)
                {
                    work.push_back((
                        edge.from,
                        self.events[edge.from].len(),
                        earlier || self.back_edges.contains(&edge.from),
                        branch.or(edge.branch),
                    ));
                }
            }
        }
        None
    }

    fn branch_into(&self, mut block: BlockId) -> Option<(&'a Range<u32>, bool)> {
        // Walk a straight arm back to the branch that entered it, not through a join.
        while let [edge] = self.incoming[block].as_slice() {
            if self.back_edges.contains(&edge.from) {
                return None;
            }
            if edge.branch.is_some() {
                return edge.branch;
            }
            block = edge.from;
        }
        None
    }
}

/// The moves that were possible at the failing use and have not been reported yet.
struct MoveSearch<'a> {
    binding: usize,
    origins: &'a [usize],
    active: &'a [bool],
    maybe: bool,
}

fn whole(access: &Access) -> bool {
    access.range.len() == access.variable.len()
}

fn edges(exit: &Exit) -> impl Iterator<Item = (BlockId, Option<(&Range<u32>, bool)>)> {
    match exit {
        Exit::Jump(to) => [Some((*to, None)), None],
        Exit::Branch { yes, no, condition } => [
            Some((*yes, condition.as_ref().map(|span| (span, true)))),
            Some((*no, condition.as_ref().map(|span| (span, false)))),
        ],
        Exit::Return(_) | Exit::Stop(_) | Exit::Fallthrough => [None, None],
    }
    .into_iter()
    .flatten()
}

/// A shortest path back to an actual move, with its source explanation.
struct Witness<'a> {
    access: &'a Access,
    note: Option<&'a Note>,
    earlier: bool,
    branch: Option<(&'a Range<u32>, bool)>,
}

impl Witness<'_> {
    fn diagnostic(
        &self,
        source: &Arc<Source>,
        access: &Access,
        note: Option<&Note>,
        name: &str,
        maybe: bool,
    ) -> Diagnostic {
        let maybe = maybe && !self.earlier;
        let message = if maybe {
            format!("Cannot use {name} because it may have been moved")
        } else {
            format!("Cannot use {name} after it was moved")
        };
        let at = access.range.start;
        let mut diagnostic = Diagnostic::error("M3101", message)
            .at(Span::new(source, at..at + name.len() as u32))
            .with_related("moved", Span::new(source, self.access.range.clone()));
        let cause = if self.earlier {
            if let Some(Note::CopyInto {
                local: Some(local), ..
            }) = self.note
            {
                format!(
                    "An earlier pass through the loop moved {name} into {}.",
                    spelling(source, local)
                )
            } else {
                format!("An earlier pass through the loop moved {name}.")
            }
        } else if maybe {
            if let Some((condition, truth)) = self.branch {
                let label = if truth { "when true" } else { "when false" };
                diagnostic = diagnostic.with_related(label, Span::new(source, condition.clone()));
            }
            format!("This branch moves {name}.")
        } else if let (Some(Note::Call(callee)), Some(Note::Target { statement, value })) =
            (self.note, note)
            && value.contains(&self.access.range.start)
        {
            format!(
                "The call to {} moves {name} before the assignment to {}.",
                spelling(source, callee),
                spelling(source, statement)
            )
        } else {
            format!("The earlier use moves {name}.")
        };
        diagnostic
            .with_cause(cause)
            .with_help(self.help(source, name))
    }

    fn help(&self, source: &Source, name: &str) -> String {
        match self.note {
            Some(Note::Generator) => "Create a new generator for each pass.".to_owned(),
            Some(Note::ExplicitCopy) => format!("Omit move to copy {name}."),
            Some(Note::CopyInto { statement, local })
                if statement.len() < 120 && !spelling(source, statement).contains('\n') =>
            {
                let mut replacement = spelling(source, statement).to_owned();
                replacement.insert_str(
                    (self.access.range.end - statement.start) as usize,
                    ".copy()",
                );
                let action = if local.is_some() { "save" } else { "store" };
                format!("Use {replacement} to keep {name} and {action} an independent copy.")
            }
            _ if self.earlier => format!("Give {name} a new value before the next pass."),
            _ => format!("Move {name} after its last use."),
        }
    }
}

fn spelling<'a>(source: &'a Source, range: &Range<u32>) -> &'a str {
    &source.text()[range.start as usize..range.end as usize]
}
