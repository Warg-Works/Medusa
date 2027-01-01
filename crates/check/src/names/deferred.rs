//! Run type checks at their original source and graph position when their inputs settle.

use super::{
    Body,
    flow::{BlockId, GraphEntry},
};
use crate::{
    inference::{Pending, Ready},
    states::TypeState,
    types::ValueType,
};
use std::collections::HashSet;
use syntax::Node;

type Check<'a, 'b> = Box<dyn FnOnce(&mut Body<'a, 'b>) -> Option<ValueType> + 'b>;

/// One check scheduled once, with one notification per distinct unresolved input.
pub(super) struct Deferred<'a, 'b> {
    check: Check<'a, 'b>,
    remaining: usize,
    block: BlockId,
    projections: Vec<Pending>,
}

impl<'a: 'b, 'b> Body<'a, 'b> {
    /// The unsettled inputs among these values, in their order.
    pub(super) fn open_inputs(&self, values: impl IntoIterator<Item = Node<'a>>) -> Vec<Pending> {
        values
            .into_iter()
            .filter_map(|value| match self.type_state(value) {
                TypeState::Open(pending) => Some(pending),
                _ => None,
            })
            .collect()
    }

    pub(super) fn require(
        &mut self,
        nodes: impl IntoIterator<Item = Node<'a>>,
        check: impl FnOnce(&mut Self) -> Option<ValueType> + 'b,
    ) -> TypeState {
        let mut open = Vec::new();
        for node in nodes {
            match self.type_state(node) {
                TypeState::Known(_) => {}
                TypeState::Open(pending) => open.push(pending),
                state => return state,
            }
        }
        if open.is_empty() {
            check(self).map_or(TypeState::NoValue, TypeState::Known)
        } else {
            TypeState::Open(self.defer(open, check))
        }
    }

    pub(super) fn defer(
        &mut self,
        inputs: impl IntoIterator<Item = Pending>,
        check: impl FnOnce(&mut Self) -> Option<ValueType> + 'b,
    ) -> Pending {
        let inputs: HashSet<_> = inputs.into_iter().collect();
        debug_assert!(!inputs.is_empty());
        let output = self.inference.operation();
        self.graph_entry(GraphEntry::Waiting(output));
        self.deferred.insert(
            output,
            Deferred {
                check: Box::new(check),
                remaining: inputs.len(),
                block: self.block,
                projections: Vec::new(),
            },
        );
        for input in inputs {
            self.inference
                .wait_for(input, Ready::Operation { input, output });
        }
        output
    }

    /// Check the shape once, then settle all of the independently used parts.
    pub(super) fn defer_parts(
        &mut self,
        input: Pending,
        count: usize,
        check: impl FnOnce(&mut Self) -> Option<Vec<ValueType>> + 'b,
    ) -> Vec<Pending> {
        let outputs: Vec<_> = (0..count).map(|_| self.inference.operation()).collect();
        let parts = outputs.clone();
        let operation = self.defer([input], move |body| {
            let mut types = check(body).into_iter().flatten();
            for part in parts {
                body.inference.resolve(part, types.next());
            }
            None
        });
        self.deferred
            .get_mut(&operation)
            .expect("projection check")
            .projections = outputs.clone();
        outputs
    }

    pub(super) fn defer_value(
        &mut self,
        node: Node<'a>,
        operands: impl IntoIterator<Item = Node<'a>>,
        check: impl FnOnce(&mut Self) -> Option<ValueType> + 'b,
    ) -> bool {
        let inputs = self.open_inputs(operands);
        if inputs.is_empty() {
            return false;
        }
        let output = self.defer(inputs, move |body| {
            let ty = check(body);
            if ty.is_none() {
                body.inherit_undecided(node);
            }
            ty
        });
        self.remember_pending(node, output);
        true
    }

    pub(super) fn settle_open_types(&mut self) {
        let start = self.checked.diagnostics.len();
        let block = self.block;
        while let Some(work) = self.inference.next() {
            match work {
                Ready::Append {
                    receiver,
                    argument,
                    site,
                } => {
                    let ty = self.inference.known(argument);
                    let failed = self.inference.failed(argument);
                    self.inference
                        .constrain(receiver, site, ty, failed, self.source, self.checked);
                }
                Ready::Operation { input, output } => {
                    let Some(work) = self.deferred.get_mut(&output) else {
                        continue;
                    };
                    if self.inference.failed(input) {
                        let work = self.deferred.remove(&output).expect("failed check");
                        for part in work.projections {
                            self.inference.resolve(part, None);
                        }
                        self.inference.resolve(output, None);
                    } else {
                        work.remaining -= 1;
                        if work.remaining == 0 {
                            let work = self.deferred.remove(&output).expect("ready check");
                            self.block = work.block;
                            self.late_slot = Some(output);
                            let result = (work.check)(self);
                            self.late_slot = None;
                            self.inference.resolve(output, result);
                        }
                    }
                }
            }
        }
        self.block = block;
        // A late error does not belong to the statement supplying the last type.
        self.deferred_diagnostics
            .extend(self.checked.diagnostics.drain(start..));
    }
}
