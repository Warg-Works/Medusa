//! Find reads of moved or uninitialized bindings after their flow states settle.
//! @spec FR-11

use super::{
    access::{Access, Contract, Note, handover},
    flow::{BlockId, BranchSite, Exit, Graph, GraphEntry, ScopeExit},
};
use crate::Checked;
use report::{Diagnostic, Source, Span};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap, VecDeque},
    ops::Range,
    sync::Arc,
};

pub(super) mod cleanup;
mod deciding;
mod order;
mod selection;
use deciding::{Deciding, Reason};

pub(super) fn check(source: &Arc<Source>, checked: &mut Checked) {
    let mut diagnostics = Vec::new();
    let mut inferred = HashMap::new();
    for (_, graph) in &checked.bodies {
        if (graph.function.is_some() || graph.inline)
            && !graph.readiness.type_error
            && graph.readiness.reason.is_none()
        {
            handover::inferred(graph, &mut inferred);
        }
    }
    let hidden: HashMap<_, _> = checked
        .bodies
        .iter()
        .filter_map(|(_, graph)| {
            let definition = graph.function?;
            let input = graph
                .parameters
                .iter()
                .filter(|p| inferred.contains_key(&p.name.start))
                .min_by_key(|p| p.name.start)?;
            Some((definition, input.name.clone()))
        })
        .collect();
    let mut bodies: Vec<_> = checked
        .bodies
        .iter()
        .enumerate()
        .filter_map(|(index, (_, body))| {
            (body.function.is_some() || body.constant.is_some()).then_some(index)
        })
        .collect();
    while let Some(index) = bodies.pop() {
        if checked.bodies[index].1.readiness.type_error {
            continue;
        }
        if checked.bodies[index].1.readiness.reason.is_some() {
            short_closure_takes(
                source,
                &mut checked.bodies,
                index,
                &inferred,
                &mut diagnostics,
            );
            continue;
        }
        let (body, graph) = &mut checked.bodies[index];
        for use_site in &graph.used_functions {
            if let Some(parameter) = hidden.get(&use_site.declaration) {
                let take = &inferred[&parameter.start];
                let name = spelling(source, &use_site.at);
                let input = spelling(source, parameter);
                let ty = &use_site.ty;
                diagnostics.push(
                    Diagnostic::error(
                        "M3113",
                        format!("Cannot use {name} as a value without owned {input}"),
                    )
                    .at(Span::new(source, use_site.at.clone()))
                    .with_related("parameter", Span::new(source, parameter.clone()))
                    .with_related("takes ownership", Span::new(source, take.at.clone()))
                    .with_cause(format!(
                        "The type {ty} does not say that {name} takes ownership of {input}."
                    ))
                    .with_help(format!(
                        "Declare the parameter as owned {input}, so that its type says so."
                    )),
                );
            }
        }
        if graph.constant.is_some() {
            continue;
        }
        diagnostics.append(&mut graph.denied);
        diagnostics.extend(
            graph
                .handovers
                .iter_mut()
                .filter_map(|call| call.diagnostic(source, &inferred)),
        );
        parameter_accesses(graph, &inferred, &mut checked.parameter_accesses);
        bodies.extend(graph.operations.iter().filter_map(|entry| match entry {
            GraphEntry::Closure { body, block } if graph.reachable(*block) => Some(*body),
            _ => None,
        }));
        if let Some(mut moves) = Moves::new(graph, None) {
            moves.solve();
            moves.report(source, body.end, &mut diagnostics);
        }
    }
    diagnostics.sort_by_key(|error| error.span.as_ref().map(|span| span.start));
    checked.diagnostics.extend(diagnostics);
}

/// A short closure leaves its function out, but what it may take is settled by its own
/// parameters (D-52). Only those messages are given for a function that is left out.
fn short_closure_takes(
    source: &Arc<Source>,
    bodies: &mut [(Range<u32>, Graph)],
    function: usize,
    inferred: &HashMap<u32, handover::Take>,
    out: &mut Vec<Diagnostic>,
) {
    let mut pending = vec![function];
    while let Some(index) = pending.pop() {
        let graph = &mut bodies[index].1;
        pending.extend(graph.operations.iter().filter_map(|entry| match entry {
            GraphEntry::Closure { body, block } if graph.reachable(*block) => Some(*body),
            _ => None,
        }));
        if !graph.short_closure {
            continue;
        }
        let mut found = std::mem::take(&mut graph.denied);
        found.extend(
            graph
                .handovers
                .iter_mut()
                .filter_map(|call| call.diagnostic(source, inferred)),
        );
        out.extend(found.into_iter().filter(|error| {
            error.code == "M3107"
                && error.related.iter().any(|related| {
                    related.label == "parameter"
                        && graph
                            .parameters
                            .iter()
                            .any(|input| input.name.start == related.span.start)
                })
        }));
    }
}

fn parameter_accesses(
    graph: &Graph,
    takes: &HashMap<u32, handover::Take>,
    out: &mut BTreeMap<u32, &'static str>,
) {
    for parameter in &graph.parameters {
        let access = parameter.word.unwrap_or_else(|| {
            if takes.contains_key(&parameter.name.start) {
                "owned"
            } else if parameter.copyable {
                "copy"
            } else {
                "read"
            }
        });
        out.insert(parameter.name.start, access);
    }
}

/// Dense sets of possible live bindings, missing initializations and last moves.
#[derive(Clone, PartialEq, Eq)]
struct State {
    live: Vec<u64>,
    uninitialized: Vec<u64>,
    gone: Vec<u64>,
    // Replacements change the current type without changing cleanup order.
    births: Vec<u64>,
    // The sites that may have given a binding its place in the order of clean-up.
    first_births: Vec<u64>,
    order: Vec<u64>,
}

impl State {
    fn entry(bindings: usize, places: usize, moves: usize) -> Self {
        Self {
            live: vec![u64::MAX; places.div_ceil(64)],
            uninitialized: vec![0; bindings.div_ceil(64)],
            gone: vec![0; moves.div_ceil(64)],
            births: Vec::new(),
            first_births: Vec::new(),
            order: Vec::new(),
        }
    }

    fn merge(&mut self, other: &Self) -> bool {
        let mut changed = false;
        for (word, other) in self
            .live
            .iter_mut()
            .chain(&mut self.uninitialized)
            .chain(&mut self.gone)
            .chain(&mut self.births)
            .chain(&mut self.first_births)
            .chain(&mut self.order)
            .zip(
                other
                    .live
                    .iter()
                    .chain(&other.uninitialized)
                    .chain(&other.gone)
                    .chain(&other.births)
                    .chain(&other.first_births)
                    .chain(&other.order),
            )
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
    place: usize,
    order: usize,
    action: Action<'a>,
    selection: Option<BlockId>,
}

enum Action<'a> {
    Reset,
    DeclareEmpty,
    Initialize(Option<usize>, &'a Access),
    Leave(&'a ScopeExit),
    Use(&'a Access, Option<&'a Note>, Effect),
    CallChoice { first: usize, skip_possible: bool },
}

/// Evaluation may leave a place alone, take it, or replace its contents.
#[derive(Clone, Copy)]
enum Effect {
    Read,
    Move(usize),
    Store,
}

/// An incoming edge, with the reason it was taken when that has source text.
#[derive(Clone, Copy)]
struct Incoming {
    from: BlockId,
}

/// Only prefixes and subtrees of a projected place can share its move facts.
#[derive(Default)]
struct Neighbors {
    parents: Vec<usize>,
    children: [Range<usize>; 2],
    moves: Vec<usize>,
}

type MoveSite<'a> = (&'a Access, Option<&'a Note>);
type MissingWrite<'a> = (&'a Contract, Range<u32>, bool);

/// Block-local events and the states of exactly those blocks the entry can reach.
struct Moves<'a> {
    exits: Vec<&'a Exit>,
    incoming: Vec<Vec<Incoming>>,
    events: Vec<Vec<Event<'a>>>,
    origins: Vec<Range<usize>>,
    origin_sites: Vec<Option<MoveSite<'a>>>,
    write_parameters: Vec<(usize, &'a Contract)>,
    places: Vec<Vec<usize>>,
    neighbors: Vec<Neighbors>,
    entries: Vec<Option<State>>,
    back_edges: &'a std::collections::HashSet<BlockId>,
    cleanup: Option<&'a cleanup::Bindings>,
    ids: HashMap<u32, usize>,
    slots: HashMap<(usize, &'a str), usize>,
    birth_ranges: Vec<Range<usize>>,
    order: order::Layout,
}

impl<'a> Moves<'a> {
    fn new(graph: &'a Graph, cleanup: Option<&'a cleanup::Bindings>) -> Option<Self> {
        let mut ids = HashMap::new();
        let mut counts = Vec::new();
        for entry in &graph.operations {
            let (place, count) = match entry {
                GraphEntry::Access { access, note, .. } if access.kind == "move" => (
                    &access.variable,
                    usize::from(tracks_move(access, note.as_ref())),
                ),
                GraphEntry::Uninitialized { name, .. } => (name, 0),
                GraphEntry::Access {
                    access,
                    store: true,
                    ty: Some(_),
                    ..
                } if cleanup.is_some() && !access.projection().is_empty() => (&access.variable, 0),
                _ => continue,
            };
            let id = *ids.entry(place.start).or_insert_with(|| {
                counts.push(0);
                counts.len() - 1
            });
            counts[id] += count;
        }
        if let Some(cleanup) = cleanup {
            for &at in cleanup.ranges.keys() {
                ids.entry(at).or_insert_with(|| {
                    counts.push(0);
                    counts.len() - 1
                });
            }
        }
        if counts.is_empty() && cleanup.is_none() {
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
        let mut origin_places = vec![0; origins.last().map_or(0, |range| range.end)];
        let mut origin_sites = vec![None; origin_places.len()];
        let mut write_parameters = Vec::new();
        let mut kept = vec![false; ids.len()];
        for parameter in graph
            .parameters
            .iter()
            .filter(|parameter| parameter.word == Some("write"))
        {
            if let Some(&binding) = ids.get(&parameter.name.start) {
                kept[binding] = true;
                write_parameters.push((binding, parameter));
            }
        }
        let mut paths = Vec::new();
        let mut slots = HashMap::new();
        let mut places = vec![Vec::new(); ids.len()];
        let mut birth_ranges = Vec::new();
        if let Some(cleanup) = cleanup {
            birth_ranges.resize(ids.len(), 0..0);
            for (&at, range) in &cleanup.ranges {
                let binding = ids[&at];
                birth_ranges[binding] = range.clone();
                for path in &cleanup.paths[&at] {
                    let id = paths.len();
                    paths.push(path.as_str());
                    places[binding].push(id);
                    slots.insert((binding, path.as_str()), id);
                }
            }
        }
        let order = cleanup.map_or_else(order::Layout::default, |cleanup| {
            let mut followed = vec![false; ids.len()];
            for &at in cleanup.ranges.keys() {
                followed[ids[&at]] = cleanup.may_move_place(at);
            }
            order::Layout::new(followed.into_iter())
        });
        let exits: Vec<_> = graph.exits().collect();
        let mut events: Vec<_> = (0..exits.len()).map(|_| Vec::new()).collect();
        let mut selections = HashMap::new();
        for (at, entry) in graph.operations.iter().enumerate() {
            match entry {
                GraphEntry::Select { site, block } => {
                    selections.insert(*site, *block);
                }
                GraphEntry::Access {
                    access,
                    block,
                    note,
                    store,
                    selection,
                    ..
                } => {
                    let Some(&binding) = ids.get(&access.variable.start) else {
                        continue;
                    };
                    let path = access.projection();
                    let place = *slots.entry((binding, path)).or_insert_with(|| {
                        let id = paths.len();
                        paths.push(path);
                        places[binding].push(id);
                        id
                    });
                    let action = if access.kind == "assign" && path.is_empty() {
                        if let Some(cleanup) = cleanup {
                            Action::Initialize(cleanup.at_operation.get(&at).copied(), access)
                        } else {
                            Action::Reset
                        }
                    } else {
                        let effect = if tracks_move(access, note.as_ref()) {
                            let origin = next[binding];
                            next[binding] += 1;
                            origin_places[origin] = place;
                            origin_sites[origin] = Some((access, note.as_ref()));
                            Effect::Move(origin)
                        } else if *store {
                            Effect::Store
                        } else {
                            Effect::Read
                        };
                        Action::Use(access, note.as_ref(), effect)
                    };
                    events[*block].push(Event {
                        binding,
                        place,
                        order: at,
                        action,
                        selection: selection.and_then(|site| selections.get(&site).copied()),
                    });
                }
                GraphEntry::Leave(exit) => {
                    if cleanup.is_some() {
                        events[exit.block].push(Event {
                            binding: 0,
                            place: 0,
                            order: at,
                            action: Action::Leave(exit),
                            selection: None,
                        });
                    }
                    for place in &exit.bindings {
                        if let Some(&binding) = ids.get(&place.start)
                            && !kept[binding]
                        {
                            events[exit.block].push(Event {
                                binding,
                                place: 0,
                                order: at,
                                action: if cleanup.is_some() {
                                    Action::DeclareEmpty
                                } else {
                                    Action::Reset
                                },
                                selection: None,
                            });
                        }
                    }
                }
                GraphEntry::Uninitialized { block, name } => events[*block].push(Event {
                    binding: ids[&name.start],
                    place: 0,
                    order: at,
                    action: Action::DeclareEmpty,
                    selection: None,
                }),
                GraphEntry::CallChoice {
                    block,
                    accesses,
                    choices,
                } => {
                    let steps = &mut events[*block];
                    let first = steps.partition_point(|event| event.order < at - accesses);
                    if steps[first..]
                        .iter()
                        .any(|event| matches!(event.action, Action::Use(_, _, Effect::Move(_))))
                    {
                        let skip_possible = *choices > steps.len() - first;
                        steps.push(Event {
                            binding: 0,
                            place: 0,
                            order: at,
                            action: Action::CallChoice {
                                first,
                                skip_possible,
                            },
                            selection: None,
                        });
                    }
                }
                _ => {}
            }
        }
        let mut neighbors: Vec<_> = paths.iter().map(|_| Neighbors::default()).collect();
        for (binding, places) in places.iter_mut().enumerate() {
            if places.len() < 2 {
                continue;
            }
            places.sort_unstable_by_key(|&place| paths[place]);
            for &place in &*places {
                let path = paths[place];
                let adjacent = &mut neighbors[place];
                adjacent.parents.extend(
                    path.match_indices(['.', '['])
                        .filter_map(|(end, _)| slots.get(&(binding, &path[..end])).copied()),
                );
                for (child, delimiter) in adjacent.children.iter_mut().zip(['.', '[']) {
                    let prefix = format!("{path}{delimiter}");
                    let start = places.partition_point(|&id| paths[id] < prefix.as_str());
                    let count =
                        places[start..].partition_point(|&id| paths[id].starts_with(&prefix));
                    *child = start..start + count;
                }
            }
        }
        for (origin, place) in origin_places.into_iter().enumerate() {
            neighbors[place].moves.push(origin);
        }
        let mut incoming = vec![Vec::new(); exits.len()];
        for (from, exit) in exits.iter().enumerate() {
            for (to, _) in edges(exit) {
                incoming[to].push(Incoming { from });
            }
        }
        let entries = vec![None; exits.len()];
        Some(Self {
            exits,
            incoming,
            events,
            origins,
            origin_sites,
            write_parameters,
            places,
            neighbors,
            entries,
            back_edges: &graph.back_edges,
            cleanup,
            ids: if cleanup.is_some() {
                ids
            } else {
                HashMap::new()
            },
            slots: if cleanup.is_some() {
                slots
            } else {
                HashMap::new()
            },
            birth_ranges,
            order,
        })
    }

    fn within(&self, binding: usize, place: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(place).chain(
            self.neighbors[place]
                .children
                .iter()
                .flat_map(move |range| self.places[binding][range.clone()].iter().copied()),
        )
    }

    fn overlapping(&self, binding: usize, place: usize) -> impl Iterator<Item = usize> + '_ {
        self.within(binding, place)
            .chain(self.neighbors[place].parents.iter().copied())
    }

    fn moves_in(&self, places: impl Iterator<Item = usize>) -> impl Iterator<Item = usize> {
        places.flat_map(move |place| self.neighbors[place].moves.iter().copied())
    }

    fn apply(&self, block: BlockId, at: usize, state: &mut State) {
        let event = &self.events[block][at];
        if let Action::CallChoice {
            first,
            skip_possible,
        } = event.action
        {
            let mut joined = skip_possible.then(|| state.clone());
            for alternative in &self.events[block][first..at] {
                let mut out = state.clone();
                self.apply_effect(alternative, &mut out);
                if let Some(joined) = &mut joined {
                    joined.merge(&out);
                } else {
                    joined = Some(out);
                }
            }
            *state = joined.expect("a choice has a reachable alternative");
        } else if event.selection.is_none()
            || !matches!(event.action, Action::Use(_, _, Effect::Move(_)))
        {
            self.apply_effect(event, state);
        }
    }

    fn apply_effect(&self, event: &Event<'_>, state: &mut State) {
        let id = event.binding;
        match event.action {
            Action::Reset => self.reset(id, state, false),
            Action::DeclareEmpty => {
                self.reset(id, state, true);
                if self.cleanup.is_some() {
                    self.lose_place(id, state);
                }
            }
            Action::Initialize(birth, _) => self.initialize(id, birth, state),
            Action::Use(access, _, Effect::Move(origin)) if contains(&state.live, event.place) => {
                for place in self.overlapping(id, event.place) {
                    set(&mut state.live, place, false);
                }
                if self.cleanup.is_some() && access.projection().is_empty() {
                    self.lose_place(id, state);
                }
                // A path on which the place was already gone keeps its original move.
                set(&mut state.gone, origin, true);
            }
            Action::Use(_, _, Effect::Store) => {
                for origin in self.moves_in(self.within(id, event.place)) {
                    set(&mut state.gone, origin, false);
                }
                if !contains(&state.uninitialized, id) {
                    for place in self.overlapping(id, event.place) {
                        if !contains(&state.live, place)
                            && !self
                                .moves_in(self.overlapping(id, place))
                                .any(|origin| contains(&state.gone, origin))
                        {
                            set(&mut state.live, place, true);
                        }
                    }
                }
            }
            Action::Use(..) | Action::Leave(_) | Action::CallChoice { .. } => {}
        }
    }

    fn reset(&self, binding: usize, state: &mut State, empty: bool) {
        for &place in &self.places[binding] {
            set(&mut state.live, place, !empty);
        }
        set(&mut state.uninitialized, binding, empty);
        for origin in self.origins[binding].clone() {
            set(&mut state.gone, origin, false);
        }
        if let Some(range) = self.birth_ranges.get(binding) {
            for birth in range.clone() {
                set(&mut state.births, birth, false);
            }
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
        let mut entry = State::entry(self.origins.len(), self.neighbors.len(), count);
        if let Some(cleanup) = self.cleanup {
            entry.births.resize(cleanup.births.len().div_ceil(64), 0);
            entry.first_births.resize(entry.births.len(), 0);
            entry.order = self.order.empty();
            // The parameters have their values in the order in which they are written.
            let mut bindings: Vec<_> = cleanup.ranges.keys().copied().collect();
            bindings.sort_unstable();
            for at in bindings {
                let binding = self.ids[&at];
                let birth = cleanup.parameters.get(&at).copied();
                self.reset(binding, &mut entry, birth.is_none());
                if let Some(birth) = birth {
                    set(&mut entry.births, birth, true);
                    set(&mut entry.first_births, birth, true);
                    self.order.appear(&mut entry.order, binding);
                }
            }
        }
        self.entries[0] = Some(entry);
        while let Some(Reverse((_, block))) = work.pop() {
            queued[block] = false;
            let mut out = self.entries[block].as_ref().expect("reached block").clone();
            for at in 0..self.events[block].len() {
                self.apply(block, at, &mut out);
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

    fn report(&self, source: &Arc<Source>, end: u32, diagnostics: &mut Vec<Diagnostic>) {
        let mut uses = Vec::new();
        let mut active = vec![false; self.origins.last().map_or(0, |range| range.end)];
        let mut missing_at_exit = vec![None; active.len()];
        for (block, entry) in self.entries.iter().enumerate() {
            let Some(mut state) = entry.clone() else {
                continue;
            };
            for (at, event) in self.events[block].iter().enumerate() {
                if let Action::Use(_, note, effect) = event.action {
                    let (mut live, mut empty, mut gone) = self.use_state(event, effect, &state);
                    if (!gone.is_empty() || empty)
                        && let Some(selection) = event.selection
                    {
                        if let Some(selected) = self.selected_state(selection, block, at) {
                            (live, empty, gone) = self.use_state(event, effect, &selected);
                        } else {
                            continue;
                        }
                    }
                    if !gone.is_empty() || empty || matches!(note, Some(Note::Destructor { .. })) {
                        gone.sort_unstable();
                        uses.push((event.order, block, at, live, empty, gone));
                    }
                    if let Effect::Move(id) = effect {
                        active[id] = live;
                    }
                }
                self.apply(block, at, &mut state);
            }
            self.find_missing_at_exit(block, end, &state, &mut missing_at_exit);
        }
        self.report_missing_write_values(source, missing_at_exit, diagnostics);
        uses.sort_unstable_by_key(|&(order, ..)| order);
        let mut reported = vec![false; active.len()];
        let mut reported_uninitialized = vec![false; self.origins.len()];
        for (_, block, at, maybe, empty, mut gone) in uses {
            let event = &self.events[block][at];
            let Action::Use(access, note, _) = event.action else {
                unreachable!()
            };
            if gone.is_empty() {
                if empty && !std::mem::replace(&mut reported_uninitialized[event.binding], true) {
                    let branch = maybe
                        .then(|| self.deciding_condition(block, at, None))
                        .flatten()
                        .map(|why| (why.site, why.truth));
                    diagnostics.push(uninitialized(source, access, branch));
                } else if !empty
                    && let Some(Note::Destructor {
                        declaration,
                        owner,
                        spelling,
                    }) = note
                {
                    diagnostics.push(destructor(
                        source,
                        &access.range,
                        declaration,
                        owner,
                        spelling.as_deref(),
                    ));
                }
                continue;
            }
            gone.retain(|&id| !std::mem::replace(&mut reported[id], true));
            if gone.is_empty() {
                continue;
            }
            if let Some(trace) = self.trace(block, at, event.binding, |action| {
                matches!(action, Action::Use(_, _, Effect::Move(id))
                    if active[*id] && gone.binary_search(id).is_ok())
            }) && let Action::Use(moved, move_note, Effect::Move(origin)) = trace.event.action
            {
                let witness = Witness {
                    access: moved,
                    note: move_note,
                    earlier: trace.earlier,
                    branch: if maybe && !trace.earlier {
                        self.deciding_condition(block, at, Some(origin))
                    } else {
                        None
                    },
                };
                diagnostics.push(witness.diagnostic(source, access, note, maybe));
            }
        }
    }

    fn report_missing_write_values(
        &self,
        source: &Arc<Source>,
        failures: Vec<Option<MissingWrite<'a>>>,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let mut groups = HashMap::new();
        for (site, failure) in self.origin_sites.iter().zip(&failures) {
            if let (Some((access, Some(Note::UnpackWhole(_)))), Some((_, at, _))) = (site, failure)
            {
                *groups
                    .entry((access.range.clone(), at.clone()))
                    .or_insert(0) += 1;
            }
        }
        for (site, failure) in self.origin_sites.iter().zip(failures) {
            let (Some((access, note)), Some((parameter, at, explicit))) = (site, failure) else {
                continue;
            };
            let whole = if let Some(Note::UnpackWhole(parts)) = note {
                let seen = groups
                    .get_mut(&(access.range.clone(), at.clone()))
                    .expect("counted take");
                if *seen == 0 {
                    continue;
                }
                let whole = *seen == *parts;
                if whole {
                    *seen = 0;
                }
                whole
            } else {
                access.projection().is_empty()
            };
            diagnostics.push(missing_write_value(
                source, parameter, access, at, explicit, whole,
            ));
        }
    }

    fn use_state(
        &self,
        event: &Event<'_>,
        effect: Effect,
        state: &State,
    ) -> (bool, bool, Vec<usize>) {
        let present = |id: &usize| contains(&state.gone, *id);
        let gone = if matches!(effect, Effect::Store) {
            self.moves_in(self.neighbors[event.place].parents.iter().copied())
                .filter(present)
                .collect()
        } else {
            self.moves_in(self.overlapping(event.binding, event.place))
                .filter(present)
                .collect()
        };
        (
            contains(&state.live, event.place),
            contains(&state.uninitialized, event.binding),
            gone,
        )
    }

    fn find_missing_at_exit(
        &self,
        block: BlockId,
        end: u32,
        state: &State,
        missing: &mut [Option<MissingWrite<'a>>],
    ) {
        if self.write_parameters.is_empty() {
            return;
        }
        let (at, explicit) = match self.exits[block] {
            Exit::Return(at) => (at.clone(), true),
            Exit::Fallthrough => (end..end, false),
            _ => return,
        };
        // Prefer the first explicit return if the same take can reach several exits.
        let order = (explicit, Reverse(at.start));
        for &(binding, parameter) in &self.write_parameters {
            for origin in self.origins[binding]
                .clone()
                .filter(|&id| contains(&state.gone, id))
            {
                if missing[origin]
                    .as_ref()
                    .is_none_or(|(_, earlier, was_explicit)| {
                        order > (*was_explicit, Reverse(earlier.start))
                    })
                {
                    missing[origin] = Some((parameter, at.clone(), explicit));
                }
            }
        }
    }

    fn trace(
        &self,
        block: BlockId,
        at: usize,
        binding: usize,
        reaches: impl Fn(&Action<'a>) -> bool,
    ) -> Option<Trace<'_, 'a>> {
        let mut seen = vec![false; self.exits.len()];
        let mut work = VecDeque::from([(block, at, false)]);
        'path: while let Some((block, before, earlier)) = work.pop_front() {
            for event in self.events[block][..before]
                .iter()
                .rev()
                .filter(|event| event.binding == binding)
            {
                if reaches(&event.action) {
                    return Some(Trace { event, earlier });
                }
                if matches!(event.action, Action::Reset | Action::DeclareEmpty) {
                    continue 'path;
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
                    ));
                }
            }
        }
        None
    }
}

/// A shortest backward path to an event that explains the missing value.
struct Trace<'trace, 'a> {
    event: &'trace Event<'a>,
    earlier: bool,
}

fn tracks_move(access: &Access, note: Option<&Note>) -> bool {
    let path = access.projection();
    access.kind == "move"
        && !path.contains("[_]")
        && (!path.is_empty() || access.range.len() == access.variable.len())
        && !matches!(note, Some(Note::Destructor { .. }))
}

fn under(path: &str, parent: &str) -> bool {
    path.strip_prefix(parent)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
}

fn binding_use(source: &Source, access: &Access) -> Range<u32> {
    let written = spelling(source, &access.range);
    let head = written.trim_start_matches(|ch: char| ch == '(' || ch.is_whitespace());
    let name = spelling(source, &access.variable);
    if head.starts_with(name) {
        let start = access.range.start + (written.len() - head.len()) as u32;
        start..start + name.len() as u32
    } else {
        access.range.clone()
    }
}

fn condition_range(site: &BranchSite) -> &Range<u32> {
    match site {
        BranchSite::Test(range) | BranchSite::Loop(range) => range,
    }
}

fn edges(exit: &Exit) -> impl Iterator<Item = (BlockId, Option<(&BranchSite, bool)>)> {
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
    branch: Option<Deciding<'a>>,
}

impl Witness<'_> {
    fn diagnostic(
        &self,
        source: &Arc<Source>,
        access: &Access,
        note: Option<&Note>,
        maybe: bool,
    ) -> Diagnostic {
        let maybe = maybe && !self.earlier;
        let partial = !self.access.projection().is_empty();
        let at = if partial {
            access.range.clone()
        } else {
            binding_use(source, access)
        };
        let name = if partial {
            place_spelling(source, access)
        } else {
            spelling(source, &access.variable)
        };
        let moved = place_spelling(source, self.access);
        let different_part = partial && self.access.projection() != access.projection();
        let message = if different_part {
            format!("Cannot use {name} after {moved} was moved")
        } else if maybe && !partial {
            format!("Cannot use {name} because it may have been moved")
        } else {
            format!("Cannot use {name} after it was moved")
        };
        let mut diagnostic = Diagnostic::error("M3101", message)
            .at(Span::new(source, at))
            .with_related("moved", Span::new(source, self.access.range.clone()));
        let cause = if self.earlier {
            if matches!(self.note, Some(Note::InvokeOnce(_))) {
                format!(
                    "An earlier pass through the loop called {moved}, and its type allows one call."
                )
            } else if let Some(Note::CopyInto {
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
            if let Some(branch) = &self.branch {
                let label = if branch.truth {
                    "when true"
                } else {
                    "when false"
                };
                let range = condition_range(branch.site);
                diagnostic = diagnostic.with_related(label, Span::new(source, range.clone()));
                if matches!(branch.reason, Reason::Supply) {
                    let condition = spelling(source, range);
                    let truth = branch.truth;
                    return diagnostic
                        .with_cause(format!(
                            "When {condition} is {truth}, {name} gets no new value."
                        ))
                        .with_help(format!("Give {name} a new value on every path."));
                }
            }
            format!("This branch moves {moved}.")
        } else if different_part && under(self.access.projection(), access.projection()) {
            let parts = if name.contains('[') || moved.ends_with(']') {
                "parts"
            } else {
                "fields"
            };
            format!("Using {name} requires all its {parts}.")
        } else if let Some(Note::InvokeOnce(ty)) = self.note {
            format!("The type {ty} allows one call, and that call uses {moved} up.")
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
            format!("The earlier use moves {moved}.")
        };
        diagnostic
            .with_cause(cause)
            .with_help(self.help(source, moved))
    }

    fn help(&self, source: &Source, name: &str) -> String {
        match self.note {
            Some(Note::InvokeOnce(_)) => {
                format!("Use the result of the first call again, or give {name} a new value.")
            }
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

fn place_spelling<'a>(source: &'a Source, access: &'a Access) -> &'a str {
    if access.projection().is_empty() {
        spelling(source, &access.variable)
    } else if access.range.len() == access.variable.len() {
        // Unpacking reads several parts at the one written tuple place.
        &access.place
    } else {
        spelling(source, &access.range)
    }
}

pub(super) fn destructor(
    source: &Arc<Source>,
    range: &Range<u32>,
    declaration: &Range<u32>,
    owner: &Range<u32>,
    written: Option<&str>,
) -> Diagnostic {
    let place = written.unwrap_or_else(|| spelling(source, range));
    let owner = spelling(source, owner);
    Diagnostic::error("M3107", format!("Cannot move {place} out of {owner}"))
        .at(Span::new(source, range.clone()))
        .with_related("destructor", Span::new(source, declaration.clone()))
        .with_cause("The destructor needs the whole value.")
        .with_help(format!(
            "Leave {place} in {owner}, or move the whole value."
        ))
}

fn uninitialized(
    source: &Arc<Source>,
    access: &Access,
    branch: Option<(&BranchSite, bool)>,
) -> Diagnostic {
    let name = spelling(source, &access.variable);
    let diagnostic =
        Diagnostic::error("M3105", format!("Cannot read {name} before it has a value"))
            .at(Span::new(source, binding_use(source, access)))
            .with_related("declared", Span::new(source, access.variable.clone()));
    match branch {
        Some((BranchSite::Loop(range), false)) => diagnostic
            .with_related("loop skipped", Span::new(source, range.clone()))
            .with_cause("The loop may run zero times.")
            .with_help(format!("Give {name} a value before the loop.")),
        Some((BranchSite::Test(range), truth)) => {
            let label = if truth { "when true" } else { "when false" };
            let condition = spelling(source, range);
            diagnostic
                .with_related(label, Span::new(source, range.clone()))
                .with_cause(format!(
                    "When {condition} is {truth}, {name} never gets a value."
                ))
                .with_help(format!(
                    "Give {name} a value in an else branch or before the if."
                ))
        }
        _ => diagnostic
            .with_cause(format!("The declaration gives {name} a type but no value."))
            .with_help(format!("Assign a value to {name} before reading it.")),
    }
}

fn missing_write_value(
    source: &Arc<Source>,
    parameter: &Contract,
    access: &Access,
    exit: Range<u32>,
    explicit: bool,
    whole: bool,
) -> Diagnostic {
    let name = spelling(source, &parameter.name);
    let moved = if whole {
        name
    } else {
        place_spelling(source, access)
    };
    let missing = if whole { "a value" } else { moved };
    let function = parameter
        .function
        .as_ref()
        .map_or("the closure", |range| spelling(source, range));
    let returned = spelling(source, &exit)
        .strip_prefix("return")
        .filter(|rest| {
            rest.is_empty()
                || rest.starts_with(|character: char| character.is_whitespace() || character == '(')
        });
    let returns_this =
        explicit && (exit == access.range || returned.is_some_and(|value| value.trim() == moved));
    let at = if explicit && returned.is_some() {
        exit.start..exit.start + "return".len() as u32
    } else {
        exit
    };
    let error = Diagnostic::error(
        "M3110",
        format!("Cannot leave write parameter {name} without {missing}"),
    )
    .at(Span::new(source, access.range.clone()))
    .with_related("parameter", Span::new(source, parameter.name.clone()))
    .with_related("exit", Span::new(source, at));
    if explicit {
        let error = error.with_cause(format!(
            "The caller needs a value for {name} when {function} returns."
        ));
        if returns_this && whole && parameter.independent_copy {
            error.with_help(format!(
                "Return {name}.copy() to leave the caller's value intact."
            ))
        } else {
            error.with_help(format!("Give {moved} a new value before this return."))
        }
    } else {
        error
            .with_cause(format!("The function can end without restoring {moved}."))
            .with_help(format!(
                "Give {moved} a new value before the function ends."
            ))
    }
}

fn spelling<'a>(source: &'a Source, range: &Range<u32>) -> &'a str {
    &source.text()[range.start as usize..range.end as usize]
}
