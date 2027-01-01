//! Finish open arithmetic when its list element types become available.

use super::{Body, arithmetic::arithmetic_action, nodes, tokens};
use crate::{inference::Ready, types::ValueType};
use std::collections::HashSet;
use syntax::Node;

/// An expression waiting for the types of one or more operands.
pub(super) struct Deferred<'a> {
    node: Node<'a>,
    expected: Option<ValueType>,
    remaining: usize,
    reachable: bool,
}

impl<'a> Body<'a, '_> {
    pub(super) fn defer_arithmetic(
        &mut self,
        node: Node<'a>,
        expected: Option<&str>,
        reachable: bool,
    ) -> bool {
        let mut inputs = HashSet::new();
        for operand in nodes(node) {
            if let Some(&pending) = self.pending.get(&operand.id())
                && self.inference.known(pending).is_none()
            {
                inputs.insert(pending);
            }
        }
        if inputs.is_empty() || !tokens(node).all(|token| arithmetic_action(token.text()).is_some())
        {
            return false;
        }
        for operand in nodes(node) {
            self.literals.hold(operand);
        }
        if nodes(node).any(|operand| self.failed.contains(&operand.id())) {
            return true;
        }
        let output = self.inference.operation();
        self.remember_pending(node, output);
        self.deferred.insert(
            output,
            Deferred {
                node,
                expected: expected.map(ValueType::from),
                remaining: inputs.len(),
                reachable,
            },
        );
        for input in inputs {
            self.inference
                .wait_for(input, Ready::Operation { input, output });
        }
        true
    }

    pub(super) fn settle_open_types(&mut self) {
        let start = self.checked.diagnostics.len();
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
                        self.deferred.remove(&output);
                        self.inference.resolve(output, None);
                        continue;
                    }
                    work.remaining -= 1;
                    if work.remaining == 0 {
                        let work = self.deferred.remove(&output).expect("ready operation");
                        let ty = self.arithmetic_type(
                            work.node,
                            work.expected.as_deref(),
                            work.reachable,
                        );
                        self.inference.resolve(output, ty);
                    }
                }
            }
        }
        // A late error belongs to the deferred operation, not the statement
        // that supplied the last type. Keep it out of the scope walk's count.
        if self.checked.diagnostics.len() > start {
            self.deferred_diagnostics
                .extend(self.checked.diagnostics.drain(start..));
        }
    }
}
