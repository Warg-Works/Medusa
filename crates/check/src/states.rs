//! Store the type state at each source expression, without guessing a missing type.

use crate::{
    inference::{Inference, Pending},
    types::ValueType,
};
use std::{collections::HashMap, ops::Range};
use syntax::Node;

/// A value's state before the graph and occurrence table are published.
#[derive(Clone)]
pub(super) enum TypeState {
    Known(ValueType),
    Open(Pending),
    Failed,
    Never,
    Later(&'static str),
    NoValue,
    Missing,
}

impl TypeState {
    pub(super) fn resolve(&self, inference: &Inference<'_>) -> Self {
        match self {
            Self::Open(pending) if inference.failed(*pending) => Self::Failed,
            Self::Open(pending) => inference
                .known(*pending)
                .map_or_else(|| self.clone(), Self::Known),
            _ => self.clone(),
        }
    }
}

/// Expression states, keyed by syntax identity rather than source text.
#[derive(Default)]
pub(super) struct States(HashMap<usize, (Range<u32>, TypeState)>);

impl States {
    pub(super) fn at(&self, node: Node<'_>) -> TypeState {
        self.0
            .get(&node.id())
            .map_or(TypeState::Missing, |(_, state)| state.clone())
    }

    pub(super) fn set(&mut self, node: Node<'_>, state: TypeState) {
        self.0.insert(node.id(), (node.range(), state));
    }

    pub(super) fn later(&self) -> impl Iterator<Item = (Range<u32>, &'static str)> + '_ {
        self.0.values().filter_map(|(range, state)| match state {
            TypeState::Later(module) => Some((range.clone(), *module)),
            _ => None,
        })
    }
}
