//! List which owners a scope exit or replacement has to clean up.

use super::{Action, Effect, Moves, State, contains, set, tracks_move};
use crate::{
    Checked, Exit,
    names::flow::{Graph, GraphEntry},
    types::ValueType,
};
use std::{
    cmp::{Ordering, Reverse},
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ops::Range,
};

/// The cleanup shape of a settled type. Only aggregates with separable parts expand.
pub(crate) enum CleanupType {
    None,
    Whole,
    Parts(Vec<(String, ValueType)>),
}

/// The new owner made at an assignment or handed in as a parameter.
pub(super) struct Birth {
    declaration: Range<u32>,
    name: String,
    ty: ValueType,
    at: u32,
}

/// Initialization sites numbered by binding so a replacement can clear the old sites.
pub(super) struct Bindings {
    pub(super) births: Vec<Birth>,
    pub(super) ranges: HashMap<u32, Range<usize>>,
    pub(super) at_operation: HashMap<usize, usize>,
    pub(super) parameters: HashMap<u32, usize>,
    pub(super) paths: HashMap<u32, BTreeSet<String>>,
    leaves: HashMap<(u32, ValueType), Vec<String>>,
    declared_empty: HashSet<u32>,
    caller_owned: HashSet<u32>,
}

impl Bindings {
    fn collect(graph: &Graph, checked: &Checked) -> Self {
        let types = &checked.cleanup_types;
        let mut pending = BTreeMap::<_, Vec<_>>::new();
        let mut lent = HashSet::new();
        let mut caller_owned = HashSet::new();
        for parameter in &graph.parameters {
            let contract = checked.parameter_access(parameter.name.start);
            if contract == Some("write") {
                // A replacement still destroys the caller's old value.
                caller_owned.insert(parameter.name.start);
            }
            if !matches!(contract, Some("owned" | "write")) {
                lent.insert(parameter.name.start);
            } else if let Some(ty) = parameter.ty.filter(|ty| owns(types, *ty)) {
                pending.entry(parameter.name.start).or_default().push((
                    None,
                    Birth {
                        declaration: parameter.name.clone(),
                        name: parameter.spelling.clone(),
                        ty,
                        at: parameter.name.start,
                    },
                ));
            }
        }
        let mut partial: HashMap<_, Vec<_>> = HashMap::new();
        for (order, entry) in graph.operations.iter().enumerate() {
            let GraphEntry::Access {
                access,
                block,
                note,
                ty,
                ..
            } = entry
            else {
                continue;
            };
            if !graph.reachable(*block) {
                continue;
            }
            let binding = access.variable.start;
            if access.kind == "assign"
                && !lent.contains(&binding)
                && let Some(ty) = ty.filter(|&ty| owns(types, ty))
            {
                pending.entry(binding).or_default().push((
                    Some(order),
                    Birth {
                        declaration: access.variable.clone(),
                        name: access.place.clone(),
                        ty,
                        at: access.range.start,
                    },
                ));
            } else if tracks_move(access, note.as_ref()) && !access.projection().is_empty() {
                partial
                    .entry(binding)
                    .or_default()
                    .push(access.projection());
            }
        }
        let mut bindings = Self {
            births: Vec::new(),
            ranges: HashMap::new(),
            at_operation: HashMap::new(),
            parameters: HashMap::new(),
            paths: HashMap::new(),
            leaves: HashMap::new(),
            declared_empty: graph
                .operations
                .iter()
                .filter_map(|entry| match entry {
                    GraphEntry::Uninitialized { name, .. } => Some(name.start),
                    _ => None,
                })
                .collect(),
            caller_owned,
        };
        for (binding, sites) in pending {
            let start = bindings.births.len();
            let mut moved = partial.remove(&binding).unwrap_or_default();
            moved.sort_unstable();
            let shapes: HashSet<_> = sites.iter().map(|(_, site)| site.ty).collect();
            let (paths, leaves) = projected_paths(types, &moved, shapes);
            bindings.paths.insert(binding, paths);
            bindings
                .leaves
                .extend(leaves.into_iter().map(|(ty, paths)| ((binding, ty), paths)));
            for (operation, site) in sites {
                let id = bindings.births.len();
                if let Some(operation) = operation {
                    bindings.at_operation.insert(operation, id);
                } else {
                    bindings.parameters.insert(binding, id);
                }
                bindings.births.push(site);
            }
            bindings
                .ranges
                .insert(binding, start..bindings.births.len());
        }
        bindings
    }

    /// Whether the binding can get a place that is not that of its first assignment. One
    /// with a single assignment, which is its declaration, cannot.
    pub(super) fn may_move_place(&self, binding: u32) -> bool {
        self.ranges[&binding].len() > 1 || self.declared_empty.contains(&binding)
    }

    fn current(&self, at: u32, state: &State) -> Option<(&Birth, Position)> {
        let range = self.ranges.get(&at)?.clone();
        let current = range
            .clone()
            .filter(|&id| contains(&state.births, id))
            .map(|id| &self.births[id])
            .min_by_key(|birth| birth.at)?;
        let given = range
            .clone()
            .filter(|&id| contains(&state.first_births, id))
            .map(|id| self.births[id].at)
            .min()
            .unwrap_or(current.at);
        let source = range.map(|id| self.births[id].at).min()?;
        Some((
            current,
            Position {
                binding: None,
                given,
                source,
            },
        ))
    }
}

/// What is left of a binding that owns something, on the paths to one point.
struct Presence {
    /// Some path still has an owning part.
    some: bool,
    /// Some path may have none.
    not_all: bool,
    /// Its parts can be taken one by one.
    split: bool,
}

impl Moves<'_> {
    fn presence(&self, binding: usize, state: &State) -> Presence {
        let mut found = Presence {
            some: false,
            not_all: contains(&state.uninitialized, binding),
            split: false,
        };
        let Some(cleanup) = self.cleanup else {
            return found;
        };
        for id in self.birth_ranges[binding]
            .clone()
            .filter(|&id| contains(&state.births, id))
        {
            let birth = &cleanup.births[id];
            let mut always = false;
            for path in &cleanup.leaves[&(birth.declaration.start, birth.ty)] {
                found.split |= !path.is_empty();
                let place = self.slots[&(binding, path.as_str())];
                if contains(&state.live, place) {
                    found.some = true;
                    always |= !self
                        .moves_in(self.overlapping(binding, place))
                        .any(|id| contains(&state.gone, id));
                }
            }
            found.not_all |= !always;
        }
        found.not_all |= !found.some;
        found
    }

    /// The binding has nothing left, so its next value initializes it anew.
    pub(super) fn lose_place(&self, binding: usize, state: &mut State) {
        if let Some(range) = self.birth_ranges.get(binding) {
            for birth in range.clone() {
                set(&mut state.first_births, birth, false);
            }
        }
        self.order.vanish(&mut state.order, binding);
    }

    /// A value that is replaced passes its place on. Where nothing is left, the assignment
    /// initializes the binding and gives it a new place (D-54).
    pub(super) fn initialize(&self, binding: usize, birth: Option<usize>, state: &mut State) {
        let left = self.presence(binding, state);
        // A whole value lost its place when it was taken. Parts keep it, since they can be
        // given back, until the whole is assigned.
        if left.split && !left.some {
            self.lose_place(binding, state);
        } else if left.split && left.not_all {
            let mut lost = state.order.clone();
            self.order.vanish(&mut lost, binding);
            for (word, lost) in state.order.iter_mut().zip(lost) {
                *word |= lost;
            }
        }
        self.reset(binding, state, birth.is_none());
        if let Some(birth) = birth {
            set(&mut state.births, birth, true);
            if left.not_all {
                set(&mut state.first_births, birth, true);
            }
            self.order.appear(&mut state.order, binding);
        } else {
            self.lose_place(binding, state);
        }
    }

    /// Put the owners of one exit in the order in which they end: the last initialized
    /// first. Where the paths disagree, the first assignments in the source decide.
    fn arrange(&self, state: &State, owners: &mut Vec<Owner>) {
        let (mut named, mut other): (Vec<_>, Vec<_>) = std::mem::take(owners)
            .into_iter()
            .partition(|(position, _)| position.binding.is_some());
        let before = |x: &Position, y: &Position| {
            let (first, second) = (x.binding.expect("named"), y.binding.expect("named"));
            self.order
                .before(&state.order, first, second, x.source < y.source)
        };
        let mut seen = HashSet::new();
        let bindings: Vec<_> = named
            .iter()
            .map(|(position, _)| *position)
            .filter(|position| seen.insert(position.binding))
            .collect();
        // Only a pair with a followed binding can differ from the source. With neither or
        // both directions there is no order that the paths agree on.
        let disagrees = bindings
            .iter()
            .any(|x| self.presence(x.binding.expect("named"), state).not_all)
            || bindings
                .iter()
                .filter(|x| self.order.follows(x.binding.expect("named")))
                .any(|x| {
                    bindings
                        .iter()
                        .any(|y| x.binding != y.binding && before(x, y) == before(y, x))
                });
        named.sort_by(|(x, _), (y, _)| {
            if x.binding == y.binding {
                Ordering::Equal
            } else if disagrees {
                y.source.cmp(&x.source)
            } else if before(x, y) {
                Ordering::Greater
            } else {
                Ordering::Less
            }
        });
        // What is left of a loop stands where the loop began.
        other.sort_by_key(|(position, _)| Reverse(position.source));
        let mut other = other.into_iter().peekable();
        for owner in named {
            let at = if disagrees {
                owner.0.source
            } else {
                owner.0.given
            };
            while let Some(loops) = other.next_if(|loops| loops.0.source > at) {
                owners.push(loops);
            }
            owners.push(owner);
        }
        owners.extend(other);
    }
}

fn owns(types: &HashMap<ValueType, CleanupType>, ty: ValueType) -> bool {
    matches!(
        types.get(&ty),
        Some(CleanupType::Whole | CleanupType::Parts(_))
    )
}

/// The owning projections of a binding, and for each of its types the projections that
/// are not split further.
type Shapes = (BTreeSet<String>, HashMap<ValueType, Vec<String>>);

fn projected_paths(
    types: &HashMap<ValueType, CleanupType>,
    moved: &[&str],
    roots: HashSet<ValueType>,
) -> Shapes {
    let mut paths = BTreeSet::new();
    let mut leaves = HashMap::new();
    for root in roots {
        let mut work = vec![(String::new(), root)];
        let mut ends = Vec::new();
        while let Some((path, ty)) = work.pop() {
            let partial = |delimiter| {
                let prefix = format!("{path}{delimiter}");
                let at = moved.partition_point(|&path| path < prefix.as_str());
                moved.get(at).is_some_and(|path| path.starts_with(&prefix))
            };
            if let Some(CleanupType::Parts(parts)) = types.get(&ty)
                && ['.', '['].into_iter().any(partial)
            {
                work.extend(
                    parts
                        .iter()
                        .filter(|(_, ty)| owns(types, *ty))
                        .map(|(suffix, ty)| (path.clone() + suffix, *ty)),
                );
            } else {
                ends.push(path.clone());
            }
            paths.insert(path);
        }
        leaves.insert(root, ends);
    }
    (paths, leaves)
}

/// Where an owner stands among those of an exit.
#[derive(Clone, Copy)]
struct Position {
    /// The variable, or none for what is not one: the rest of a loop, a lent address.
    binding: Option<usize>,
    /// The assignment that gave the variable its place.
    given: u32,
    /// The first assignment in the source.
    source: u32,
}

impl Position {
    fn at(at: u32) -> Self {
        Self {
            binding: None,
            given: at,
            source: at,
        }
    }
}

/// One cleanup entry with its position for reverse ordering.
type Owner = (Position, (Range<u32>, String, &'static str));

pub(crate) fn schedule(checked: &Checked) -> Vec<Exit> {
    let mut out = Vec::new();
    let mut bodies: Vec<_> = checked
        .bodies
        .iter()
        .enumerate()
        .filter_map(|(id, (_, graph))| graph.function.is_some().then_some(id))
        .collect();
    while let Some(id) = bodies.pop() {
        let graph = &checked.bodies[id].1;
        if graph.readiness.type_error || graph.readiness.reason.is_some() {
            continue;
        }
        bodies.extend(graph.operations.iter().filter_map(|entry| match entry {
            GraphEntry::Closure { body, block } if graph.reachable(*block) => Some(*body),
            _ => None,
        }));
        let bindings = Bindings::collect(graph, checked);
        if let Some(mut moves) = Moves::new(graph, Some(&bindings)) {
            moves.solve();
            collect_exits(graph, &moves, &bindings, &checked.cleanup_types, &mut out);
        }
    }
    out.sort_by_key(|exit| (exit.range.start, exit.range.end));
    out
}

fn collect_exits(
    graph: &Graph,
    moves: &Moves<'_>,
    bindings: &Bindings,
    types: &HashMap<ValueType, CleanupType>,
    out: &mut Vec<Exit>,
) {
    for (block, (events, entry)) in moves.events.iter().zip(&moves.entries).enumerate() {
        let Some(mut state) = entry.clone() else {
            continue;
        };
        let mut pending = Vec::<(Range<u32>, Vec<Owner>)>::new();
        for (at, event) in events.iter().enumerate() {
            let mut owners = Vec::new();
            let range = match event.action {
                Action::Leave(exit) => {
                    for declaration in &exit.bindings {
                        if bindings.caller_owned.contains(&declaration.start) {
                            continue;
                        }
                        if let Some(current) = bindings.current(declaration.start, &state) {
                            remaining(
                                moves,
                                &state,
                                types,
                                current,
                                ("", current.0.ty, false),
                                &mut owners,
                            );
                        }
                    }
                    for &at in &exit.loops {
                        if let Some((name, place)) = graph.remainders.get(&at) {
                            owners.push((Position::at(at), (name.clone(), place.clone(), "maybe")));
                        }
                    }
                    Some(exit.range.clone())
                }
                Action::Initialize(_, access) => {
                    if let Some(current) = bindings.current(access.variable.start, &state) {
                        remaining(
                            moves,
                            &state,
                            types,
                            current,
                            ("", current.0.ty, false),
                            &mut owners,
                        );
                    }
                    Some(access.range.clone())
                }
                Action::Use(access, _, Effect::Store) => {
                    if let GraphEntry::Access { ty: Some(ty), .. } = &graph.operations[event.order]
                    {
                        let at = access.variable.start;
                        let maybe = graph.dictionary_replacements.contains(&access.range);
                        if let Some(current) = bindings.current(at, &state) {
                            remaining(
                                moves,
                                &state,
                                types,
                                current,
                                (access.projection(), *ty, maybe),
                                &mut owners,
                            );
                        } else if !bindings.ranges.contains_key(&at)
                            && !access.projection().is_empty()
                            && owns(types, *ty)
                        {
                            // A lent address can replace its owner's value but has no birth here.
                            owners.push((
                                Position::at(at),
                                (
                                    access.variable.clone(),
                                    access.place.clone(),
                                    presence(maybe),
                                ),
                            ));
                        }
                    }
                    Some(access.range.clone())
                }
                _ => None,
            };
            if let Some(range) = range
                && (!owners.is_empty() || matches!(event.action, Action::Leave(_)))
            {
                if let Some((same, first)) = pending.last_mut()
                    && *same == range
                {
                    first.extend(owners);
                } else {
                    pending.push((range, owners));
                }
                if let Some((_, owners)) = pending.last_mut() {
                    moves.arrange(&state, owners);
                }
            }
            moves.apply(block, at, &mut state);
        }
        out.extend(pending.into_iter().map(|(range, owners)| Exit {
            range,
            owners: owners.into_iter().map(|(_, owner)| owner).collect(),
        }));
    }
}

fn remaining(
    moves: &Moves<'_>,
    state: &State,
    types: &HashMap<ValueType, CleanupType>,
    (birth, mut position): (&Birth, Position),
    (path, ty, conditional): (&str, ValueType, bool),
    out: &mut Vec<Owner>,
) {
    let binding = moves.ids[&birth.declaration.start];
    position.binding = Some(binding);
    let mut work = vec![(path.to_owned(), ty)];
    while let Some((path, ty)) = work.pop() {
        if !owns(types, ty) {
            continue;
        }
        let Some(&place) = moves.slots.get(&(binding, path.as_str())) else {
            continue;
        };
        let moved = |id| contains(&state.gone, id);
        if let Some(CleanupType::Parts(fields)) = types.get(&ty)
            && moves
                .moves_in(moves.within(binding, place).skip(1))
                .any(moved)
        {
            // A whole value cannot represent a partially moved value at this exit.
            work.extend(
                fields
                    .iter()
                    .map(|(suffix, ty)| (path.clone() + suffix, *ty)),
            );
        } else if contains(&state.live, place) {
            let maybe = conditional
                || contains(&state.uninitialized, binding)
                || moves.moves_in(moves.overlapping(binding, place)).any(moved);
            out.push((
                position,
                (
                    birth.declaration.clone(),
                    birth.name.clone() + &path,
                    presence(maybe),
                ),
            ));
        }
    }
}

fn presence(maybe: bool) -> &'static str {
    if maybe { "maybe" } else { "live" }
}
