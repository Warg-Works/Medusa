//! Run type checks at their original source and graph position when their inputs settle.

use super::{
    Body,
    flow::{BlockId, GraphEntry},
    nodes,
};
use crate::{
    inference::{Pending, Ready},
    states::{CheckResult, Stop, TypeState},
    types::ValueType,
};
use std::collections::HashSet;
use syntax::Node;

type Check<'a, 'b> = Box<dyn FnOnce(&mut Body<'a, 'b>) -> CheckResult + 'b>;
pub(super) type TypeMessage<'a, 'b> = Box<dyn FnOnce(&mut Body<'a, 'b>) + 'b>;

/// A rejected operand can keep gathering type evidence for the diagnostic.
#[derive(Clone, Copy)]
pub(super) struct MessageType {
    pub(super) fallback: ValueType,
    input: Option<Pending>,
}

impl MessageType {
    pub(super) fn at(fallback: ValueType, input: Option<Pending>) -> Self {
        Self { fallback, input }
    }
}

/// One check scheduled once, with one notification per distinct unresolved input.
pub(super) struct Deferred<'a, 'b> {
    check: Check<'a, 'b>,
    remaining: usize,
    block: BlockId,
    projections: Vec<Pending>,
    observe_stops: bool,
}

impl<'a: 'b, 'b> Body<'a, 'b> {
    pub(super) fn message_type(&self, node: Node<'_>, fallback: ValueType) -> MessageType {
        let input = match self.states.at(node) {
            TypeState::Open(input) if self.types.has_open_part(fallback) => Some(input),
            _ => None,
        };
        MessageType::at(fallback, input)
    }

    /// Delay only the words of an error known now, not the operation or its failure state.
    pub(super) fn type_message<const N: usize>(
        &mut self,
        types: [MessageType; N],
        emit: impl FnOnce(&mut Self, [ValueType; N]) + 'b,
    ) {
        if types.iter().all(|ty| ty.input.is_none()) {
            emit(self, types.map(|ty| ty.fallback));
        } else {
            self.type_messages.push(Box::new(move |body| {
                emit(
                    body,
                    types.map(|ty| {
                        ty.input
                            .and_then(|input| body.inference.known(input))
                            .unwrap_or(ty.fallback)
                    }),
                );
            }));
        }
    }

    pub(super) fn finish_type_messages(&mut self) {
        for emit in std::mem::take(&mut self.type_messages) {
            emit(self);
        }
    }

    pub(super) fn open_list_shape(&self, value: Node<'_>) -> Option<(Pending, ValueType)> {
        let TypeState::Open(input) = self.type_state(value) else {
            return None;
        };
        Some((input, self.inference.open_list_type(input)?))
    }

    pub(super) fn known_or_list_shape(&self, value: Node<'_>) -> Option<ValueType> {
        match self.type_state(value) {
            TypeState::Known(ty) => Some(ty),
            TypeState::Open(input) => self.inference.open_list_type(input),
            _ => None,
        }
    }

    pub(super) fn report_list_operands(&mut self, values: impl IntoIterator<Item = Node<'a>>) {
        for value in values {
            if let Some((input, _)) = self.open_list_shape(value) {
                self.inference.report_type_error(input);
            }
        }
    }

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
            TypeState::checked(check(self).ok_or(Stop::NoValue))
        } else {
            TypeState::Open(self.defer(open, check))
        }
    }

    pub(super) fn defer(
        &mut self,
        inputs: impl IntoIterator<Item = Pending>,
        check: impl FnOnce(&mut Self) -> Option<ValueType> + 'b,
    ) -> Pending {
        self.defer_check(inputs, move |body| check(body).ok_or(Stop::Failed))
    }

    pub(super) fn defer_check(
        &mut self,
        inputs: impl IntoIterator<Item = Pending>,
        check: impl FnOnce(&mut Self) -> CheckResult + 'b,
    ) -> Pending {
        self.schedule_check(inputs, false, check)
    }

    /// A replacement must observe failure as well as success to keep the old binding.
    pub(super) fn after_checks(
        &mut self,
        inputs: impl IntoIterator<Item = Pending>,
        check: impl FnOnce(&mut Self) -> CheckResult + 'b,
    ) -> Pending {
        self.schedule_check(inputs, true, check)
    }

    fn schedule_check(
        &mut self,
        inputs: impl IntoIterator<Item = Pending>,
        observe_stops: bool,
        check: impl FnOnce(&mut Self) -> CheckResult + 'b,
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
                observe_stops,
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
        let output = self.defer_check(inputs, move |body| {
            body.run_value_check(node, |body| {
                let ty = check(body);
                if ty.is_none() {
                    body.inherit_undecided(node);
                }
                ty
            })
        });
        self.remember_pending(node, output);
        true
    }

    /// Read the state of a checked expression without mistaking an earlier open
    /// state for the answer of its own deferred check.
    pub(super) fn run_value_check(
        &mut self,
        node: Node<'_>,
        check: impl FnOnce(&mut Self) -> Option<ValueType>,
    ) -> CheckResult {
        let result = check(self);
        if nodes(node).any(|operand| self.has_failure(operand)) {
            return Err(Stop::Failed);
        }
        match self.states.at(node) {
            state @ (TypeState::Failed | TypeState::Never | TypeState::Later(_)) => state.answer(),
            _ => result.ok_or(Stop::NoValue),
        }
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
                    if let Some(Stop::Later(module)) = self.inference.stopped(argument) {
                        self.inference.list_may_need(receiver, module);
                        continue;
                    }
                    let ty = self.inference.known(argument);
                    let failed = self.inference.failed(argument);
                    self.constrain_element(receiver, site, ty, failed);
                }
                Ready::Operation { input, output } => {
                    let Some(work) = self.deferred.get_mut(&output) else {
                        continue;
                    };
                    let stop = if self.inference.failed(input) {
                        Some(Stop::Failed)
                    } else {
                        self.inference.stopped(input)
                    };
                    if let Some(stop) = stop.filter(|_| !work.observe_stops) {
                        let work = self.deferred.remove(&output).expect("stopped check");
                        for part in work.projections {
                            self.inference.resolve_check(part, Err(stop));
                        }
                        self.inference.resolve_check(output, Err(stop));
                    } else {
                        work.remaining -= 1;
                        if work.remaining == 0 {
                            let work = self.deferred.remove(&output).expect("ready check");
                            self.block = work.block;
                            self.late_slot = Some(output);
                            let result = (work.check)(self);
                            self.late_slot = None;
                            self.inference.resolve_check(output, result);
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
