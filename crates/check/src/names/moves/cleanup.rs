//! List which owners a scope exit or replacement has to clean up.

use super::{Action, Effect, Moves, State, contains, tracks_move};
use crate::{
    Checked, Exit,
    names::flow::{Graph, GraphEntry},
    types::ValueType,
};
use std::{
    cmp::Reverse,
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
            caller_owned,
        };
        for (binding, sites) in pending {
            let start = bindings.births.len();
            let mut moved = partial.remove(&binding).unwrap_or_default();
            moved.sort_unstable();
            let shapes: HashSet<_> = sites.iter().map(|(_, site)| site.ty).collect();
            bindings
                .paths
                .insert(binding, projected_paths(types, &moved, shapes));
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

    fn current(&self, at: u32, state: &State) -> Option<(&Birth, u32)> {
        let range = self.ranges.get(&at)?.clone();
        let current = range
            .clone()
            .filter(|&id| contains(&state.births, id))
            .map(|id| &self.births[id])
            .min_by_key(|birth| birth.at)?;
        let order = range
            .filter(|&id| contains(&state.first_births, id))
            .map(|id| self.births[id].at)
            .min()
            .unwrap_or(current.at);
        Some((current, order))
    }
}

fn owns(types: &HashMap<ValueType, CleanupType>, ty: ValueType) -> bool {
    matches!(
        types.get(&ty),
        Some(CleanupType::Whole | CleanupType::Parts(_))
    )
}

fn projected_paths(
    types: &HashMap<ValueType, CleanupType>,
    moved: &[&str],
    roots: HashSet<ValueType>,
) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    let mut seen = HashSet::new();
    let mut work: Vec<_> = roots.into_iter().map(|ty| (String::new(), ty)).collect();
    while let Some((path, ty)) = work.pop() {
        if !seen.insert((path.clone(), ty)) {
            continue;
        }
        if let Some(CleanupType::Parts(parts)) = types.get(&ty) {
            let has_partial = ['.', '['].into_iter().any(|delimiter| {
                let prefix = format!("{path}{delimiter}");
                let at = moved.partition_point(|&path| path < prefix.as_str());
                moved.get(at).is_some_and(|path| path.starts_with(&prefix))
            });
            if has_partial {
                work.extend(
                    parts
                        .iter()
                        .filter(|(_, ty)| owns(types, *ty))
                        .map(|(suffix, ty)| (path.clone() + suffix, *ty)),
                );
            }
        }
        paths.insert(path);
    }
    paths
}

/// One cleanup entry with its initialization position for reverse ordering.
type Owner = (u32, (Range<u32>, String, &'static str));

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
                            owners.push((at, (name.clone(), place.clone(), "maybe")));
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
                                at,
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
            }
            moves.apply(block, at, &mut state);
        }
        out.extend(pending.into_iter().map(|(range, mut owners)| {
            owners.sort_by_key(|(at, _)| Reverse(*at));
            Exit {
                range,
                owners: owners.into_iter().map(|(_, owner)| owner).collect(),
            }
        }));
    }
}

fn remaining(
    moves: &Moves<'_>,
    state: &State,
    types: &HashMap<ValueType, CleanupType>,
    (birth, order): (&Birth, u32),
    (path, ty, conditional): (&str, ValueType, bool),
    out: &mut Vec<Owner>,
) {
    let binding = moves.ids[&birth.declaration.start];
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
                order,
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
