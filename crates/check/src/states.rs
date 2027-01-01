//! Store the type state at each source expression, without guessing a missing type.

use crate::{
    inference::{Inference, Pending},
    types::{TypeNames, ValueType},
};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};
use syntax::Node;

/// Why a completed check did not produce a type.
#[derive(Clone, Copy)]
pub(super) enum Stop {
    Missing,
    NoValue,
    Failed(Failure),
    Never,
    Later(&'static str),
    Open(Pending),
}

/// The cause of a refused value, kept even through deferred checks.
#[derive(Clone, Copy)]
pub(super) enum Failure {
    Message,
    Waiting(usize),
    Syntax,
    Declaration,
    Unclassified,
    Unreported,
}

impl Stop {
    pub(super) const UNCLASSIFIED_FAILURE: Self = Self::Failed(Failure::Unclassified);
}

pub(super) type CheckResult = Result<ValueType, Stop>;

/// A value's state before the graph and occurrence table are published.
#[derive(Clone)]
pub(super) enum TypeState {
    Known(ValueType),
    Open(Pending),
    Failed(Failure),
    Never,
    Later(&'static str),
    NoValue,
    Missing,
}

impl TypeState {
    pub(super) const UNCLASSIFIED_FAILURE: Self = Self::Failed(Failure::Unclassified);

    pub(super) fn answer(self) -> CheckResult {
        match self {
            Self::Known(ty) => Ok(ty),
            Self::Failed(cause) => Err(Stop::Failed(cause)),
            Self::Never => Err(Stop::Never),
            Self::Later(module) => Err(Stop::Later(module)),
            Self::NoValue => Err(Stop::NoValue),
            Self::Missing => Err(Stop::Missing),
            Self::Open(pending) => Err(Stop::Open(pending)),
        }
    }

    pub(super) fn checked(result: CheckResult) -> Self {
        match result {
            Ok(ty) => Self::Known(ty),
            Err(Stop::Missing) => Self::Missing,
            Err(Stop::NoValue) => Self::NoValue,
            Err(Stop::Failed(cause)) => Self::Failed(cause),
            Err(Stop::Never) => Self::Never,
            Err(Stop::Later(module)) => Self::Later(module),
            Err(Stop::Open(pending)) => Self::Open(pending),
        }
    }

    pub(super) fn resolve(&self, inference: &Inference<'_, '_>) -> Self {
        match self {
            Self::Open(pending) => {
                if let Some(stop) = inference.stopped(*pending) {
                    Self::checked(Err(stop))
                } else if inference.failed(*pending) {
                    Self::UNCLASSIFIED_FAILURE
                } else {
                    inference
                        .known(*pending)
                        .map_or_else(|| self.clone(), Self::Known)
                }
            }
            _ => self.clone(),
        }
    }

    pub(super) fn final_state(&self, inference: &Inference<'_, '_>) -> Self {
        match self.resolve(inference) {
            Self::Open(pending) => inference
                .final_module(pending)
                .map_or(Self::Open(pending), Self::Later),
            state => state,
        }
    }
}

/// Gaps to report after all source diagnostics are available.
#[derive(Default)]
pub(super) struct Gaps {
    ranges: Vec<Range<u32>>,
    // Older checks do not yet distinguish the root failure from its dependents.
    unexplained: Option<Range<u32>>,
}

impl Gaps {
    pub(super) fn unreported(&mut self, range: Range<u32>) {
        self.add(TypeState::Failed(Failure::Unreported), &range, false);
    }

    fn add(&mut self, state: TypeState, range: &Range<u32>, recovering: bool) {
        match state {
            TypeState::Missing if !recovering => self.ranges.push(range.clone()),
            TypeState::Failed(Failure::Unclassified)
                if self
                    .unexplained
                    .as_ref()
                    .is_none_or(|first| (range.start, range.end) < (first.start, first.end)) =>
            {
                self.unexplained = Some(range.clone());
            }
            TypeState::Failed(Failure::Unreported) => self.ranges.push(range.clone()),
            _ => {}
        }
    }

    pub(super) fn places(mut self, no_source_errors: bool) -> Vec<Range<u32>> {
        if no_source_errors && let Some(range) = self.unexplained.take() {
            self.unreported(range);
        }
        self.ranges
            .sort_unstable_by_key(|range| (range.start, range.end));
        self.ranges.dedup();
        self.ranges
    }
}

/// A stable reference independent of changes to a local binding.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Site {
    Expression(usize),
    Binding(u32),
    Literal(u32),
}

/// Values and the source occurrences that read them at the end of the walk.
#[derive(Default)]
pub(super) struct States {
    values: HashMap<Site, (Range<u32>, TypeState)>,
    occurrences: HashMap<u32, (Range<u32>, Site)>,
    expected_values: HashSet<Site>,
}

impl States {
    pub(super) fn expect(&mut self, node: Node<'_>) {
        let site = Site::Expression(node.id());
        self.values
            .entry(site)
            .or_insert_with(|| (node.range(), TypeState::Missing));
        self.expected_values.insert(site);
    }

    pub(super) fn gaps(
        &self,
        inference: &Inference<'_, '_>,
        recovering: bool,
        pending_errors: &[Option<Range<u32>>],
        gaps: &mut Gaps,
    ) {
        for site in &self.expected_values {
            let (range, state) = &self.values[site];
            // Incomplete source can have values the parser never finished.
            let state = state.final_state(inference);
            if let TypeState::Failed(Failure::Waiting(id)) = state
                && pending_errors.get(id).is_none()
            {
                gaps.unreported(range.clone());
            } else {
                gaps.add(state, range, recovering);
            }
        }
    }

    pub(super) fn at(&self, node: Node<'_>) -> TypeState {
        self.value(Site::Expression(node.id()))
    }

    pub(super) fn value(&self, site: Site) -> TypeState {
        self.values
            .get(&site)
            .map_or(TypeState::Missing, |(_, state)| state.clone())
    }

    pub(super) fn set(&mut self, node: Node<'_>, state: TypeState) {
        self.set_site(Site::Expression(node.id()), node.range(), state);
    }

    pub(super) fn set_site(&mut self, site: Site, range: Range<u32>, state: TypeState) {
        self.values.insert(site, (range, state));
    }

    pub(super) fn observe(&mut self, range: Range<u32>, site: Site) {
        self.occurrences.insert(range.start, (range, site));
    }

    pub(super) fn publish(
        &self,
        inference: &Inference<'_, '_>,
        checked: &mut crate::Checked,
        types: &TypeNames<'_>,
    ) {
        for (range, site) in self.occurrences.values() {
            if let TypeState::Known(ty) = self.value(*site).final_state(inference)
                && !types.has_open_part(ty)
            {
                checked.occurrences.record(range.clone(), ty);
            }
        }
    }

    pub(super) fn later<'a>(
        &'a self,
        inference: &'a Inference<'_, '_>,
    ) -> impl Iterator<Item = (Range<u32>, &'static str)> + 'a {
        self.values
            .values()
            .filter_map(move |(range, state)| match state.final_state(inference) {
                TypeState::Later(module) => Some((range.clone(), module)),
                _ => None,
            })
    }
}
