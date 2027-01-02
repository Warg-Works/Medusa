//! Decide which typed functions have enough information for ownership checking.

use super::{access::handover, flow::GraphEntry};
use crate::{Checked, Undecided};
use std::{
    collections::{HashMap, VecDeque},
    ops::Range,
};

/// An existing owner whose argument needs the callee's inferred access.
#[derive(Clone)]
pub(super) struct Dependency {
    pub(super) callee: u32,
    pub(super) argument: Range<u32>,
}

/// A body's own reason for waiting, and calls that may make it wait.
#[derive(Default)]
pub(super) struct Readiness {
    pub(super) reason: Option<Undecided>,
    pub(super) calls: Vec<Dependency>,
    pub(super) type_error: bool,
}

impl Readiness {
    pub(super) fn leave_out(&mut self, reason: Undecided) {
        if self.reason.as_ref().is_none_or(|earlier| {
            (reason.range.start, reason.range.end) < (earlier.range.start, earlier.range.end)
        }) {
            self.reason = Some(reason);
        }
    }
}

pub(super) fn resolve(checked: &mut Checked, syntax_errors: &[u32]) {
    let mut errors = syntax_errors.to_vec();
    errors.extend(checked.diagnostics.iter().filter_map(|error| {
        (error.severity == report::Severity::Error).then_some(error.span.as_ref()?.start)
    }));
    errors.sort_unstable();
    for (range, graph) in &mut checked.bodies {
        graph.readiness.type_error = crate::syntax_error_in(range.clone(), &errors);
    }
    capture_handovers(checked);
    let mut functions = HashMap::new();
    let mut pending = VecDeque::new();
    let mut waiting = vec![None; checked.bodies.len()];
    for (index, (_, graph)) in checked.bodies.iter().enumerate() {
        let Some(name) = graph.function.or(graph.constant) else {
            continue;
        };
        functions.insert(name, index);
        waiting[index] = if graph.readiness.type_error {
            Some("M4")
        } else {
            graph.readiness.reason.as_ref().map(|reason| reason.module)
        };
        if waiting[index].is_some() {
            pending.push_back(index);
        }
    }
    let mut callers = vec![Vec::new(); waiting.len()];
    for (index, (_, graph)) in checked.bodies.iter().enumerate() {
        if (graph.function.is_none() && graph.constant.is_none()) || graph.readiness.type_error {
            continue;
        }
        for call in &graph.readiness.calls {
            if let Some(&callee) = functions.get(&call.callee) {
                callers[callee].push(index);
            }
        }
    }
    // A cycle that has no missing information anywhere does not cause a wait.
    while let Some(callee) = pending.pop_front() {
        for &caller in &callers[callee] {
            if waiting[caller].is_none() {
                waiting[caller] = waiting[callee];
                pending.push_back(caller);
            }
        }
    }
    for (index, (_, graph)) in checked.bodies.iter_mut().enumerate() {
        if waiting[index].is_none() || graph.readiness.type_error {
            continue;
        }
        let first_call = graph
            .readiness
            .calls
            .iter()
            .filter_map(|call| {
                let module = waiting[*functions.get(&call.callee)?]?;
                Some(Undecided {
                    range: call.argument.clone(),
                    module,
                })
            })
            .min_by_key(|reason| (reason.range.start, reason.range.end));
        if let Some(reason) = first_call {
            graph.readiness.leave_out(reason);
        }
        if graph.function.is_some() {
            checked
                .left_out
                .extend(graph.readiness.reason.iter().cloned());
        }
    }
    checked
        .left_out
        .sort_unstable_by_key(|reason| (reason.range.start, reason.range.end));
}

fn capture_handovers(checked: &mut Checked) {
    let mut takes = HashMap::new();
    for (_, graph) in &checked.bodies {
        if graph.function.is_some()
            && !graph.readiness.type_error
            && graph.readiness.reason.is_none()
        {
            handover::inferred(graph, &mut takes);
        }
    }
    // Children occur before their enclosing body in the graph table.
    for index in 0..checked.bodies.len() {
        let (prior, rest) = checked.bodies.split_at_mut(index);
        let (range, graph) = &mut rest[0];
        if graph.inline {
            for call in &graph.handovers {
                if call.takes_capture(range, &takes) {
                    graph.readiness.leave_out(Undecided {
                        range: call.argument.clone(),
                        module: "M10",
                    });
                }
            }
        }
        for entry in &graph.operations {
            if let GraphEntry::Closure { body, block } = entry
                && graph.reachable(*block)
                && let Some(reason) = &prior[*body].1.readiness.reason
            {
                graph.readiness.leave_out(reason.clone());
            }
        }
    }
}
