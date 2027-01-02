//! Tie a missing `move` to its matched parameter or field and offer a source edit.

use super::{Dependency, Lowering, Note, Use, arms};
use crate::names::flow::{Exit, Graph, GraphEntry};
use report::{Diagnostic, Edit, Source, Span};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};
use syntax::{Node, Token};

/// A potentially owning call at a reachable evaluation point.
pub(in crate::names) struct Handover {
    pub(in crate::names) site: usize,
    pub(in crate::names) argument: Range<u32>,
    pub(super) function: Range<u32>,
    pub(super) end: u32,
    pub(super) place: Option<Range<u32>>,
    pub(in crate::names) binding: Option<u32>,
    pub(super) denial_at: Range<u32>,
    pub(super) refusal: Option<Diagnostic>,
    pub(super) destination: Destination,
}

/// The declaration behind a call input, or the callable when only its type is known.
#[derive(Clone)]
pub(super) enum Destination {
    Inferred(Range<u32>),
    Owned(Range<u32>),
    Field(Range<u32>),
    Callable(Range<u32>),
}

impl<'a> Lowering<'_, 'a, '_> {
    pub(super) fn call_argument(
        &mut self,
        call: Node<'a>,
        base: Node<'a>,
        args: Node<'a>,
        argument: Node<'a>,
        role: Use,
        field: Option<Token<'a>>,
    ) {
        let destination = if self.body.access.methods.contains_key(&args.id()) {
            None
        } else {
            self.handover_target(base, argument, role, field)
        };
        let callee = if matches!(role, Use::Inferred) {
            self.body.access.callees.get(&args.id()).copied()
        } else {
            None
        };
        for value in arms::alternatives(argument).unwrap_or_else(|| vec![argument]) {
            if let Some(given) = arms::moved(value) {
                for owner in arms::alternatives(given).unwrap_or_else(|| vec![given]) {
                    if let Some(place) = self.place(owner) {
                        self.effects
                            .notes
                            .insert(place.range, Note::Call(base.range()));
                    }
                }
            } else if (destination.is_some() || callee.is_some())
                && self
                    .body
                    .type_state(value)
                    .answer()
                    .is_ok_and(|ty| !self.copyable(ty))
            {
                let place = self.place(value);
                if let Some(callee) = callee
                    && place.is_some()
                {
                    self.effects
                        .dependencies
                        .entry(args.id())
                        .or_default()
                        .push(Dependency {
                            callee,
                            argument: value.range(),
                        });
                }
                if let Some(destination) = destination.clone() {
                    self.effects.handover_sites.insert(value.id());
                    self.effects
                        .handovers
                        .entry(args.id())
                        .or_default()
                        .push(Handover {
                            site: value.id(),
                            argument: value.range(),
                            function: call.range().start..args.range().start,
                            end: args.range().end,
                            binding: place.as_ref().map(|place| place.variable.start),
                            denial_at: place.as_ref().map_or_else(
                                || arms::unparenthesized(value).range(),
                                |place| place.range.clone(),
                            ),
                            place: place.map(|place| place.range),
                            refusal: None,
                            destination,
                        });
                    self.judged_arguments.insert(value.id());
                }
            }
        }
    }

    pub(super) fn handover_target(
        &self,
        base: Node<'a>,
        argument: Node<'a>,
        role: Use,
        field: Option<Token<'a>>,
    ) -> Option<Destination> {
        if let Some(field) = field {
            return Some(Destination::Field(field.range()));
        }
        let formal = self.body.access.formals.get(&argument.id());
        match role {
            Use::Inferred => Some(Destination::Inferred(formal?.range())),
            Use::Take if formal.is_some() => Some(Destination::Owned(formal?.range())),
            Use::Take if self.body.access.arguments.contains_key(&argument.id()) => {
                let callable = self
                    .place(base)
                    .map_or_else(|| base.range(), |place| place.variable);
                Some(Destination::Callable(callable))
            }
            _ => None,
        }
    }
}

/// The first whole move that made a private parameter owning.
pub(in crate::names) struct Take {
    pub(in crate::names) at: Range<u32>,
    returned: bool,
}

pub(in crate::names) fn inferred(graph: &Graph, takes: &mut HashMap<u32, Take>) {
    let mut unnamed: HashSet<_> = graph
        .parameters
        .iter()
        .filter(|parameter| parameter.word.is_none())
        .map(|parameter| parameter.name.start)
        .collect();
    if unnamed.is_empty() {
        return;
    }
    let mut returns: Vec<_> = graph
        .exits()
        .filter_map(|exit| match exit {
            Exit::Return(at) => Some(at),
            _ => None,
        })
        .collect();
    returns.sort_unstable_by_key(|at| at.start);
    for entry in &graph.operations {
        if let GraphEntry::Access { access, block, .. } = entry
            && access.kind == "move"
            && access.projection().is_empty()
            && access.range.len() == access.variable.len()
            && graph.reachable(*block)
            && unnamed.remove(&access.variable.start)
        {
            let at = access.range.clone();
            let before = returns.partition_point(|range| range.start <= at.start);
            let returned = before > 0 && at.end <= returns[before - 1].end;
            takes.insert(access.variable.start, Take { at, returned });
        }
        if unnamed.is_empty() {
            break;
        }
    }
}

impl Handover {
    pub(in crate::names) fn owning(&self, inferred: &HashMap<u32, Take>) -> bool {
        match &self.destination {
            Destination::Inferred(parameter) => inferred.contains_key(&parameter.start),
            _ => true,
        }
    }

    pub(in crate::names) fn takes_capture(
        &self,
        body: &Range<u32>,
        inferred: &HashMap<u32, Take>,
    ) -> bool {
        self.refusal.is_none()
            && self.binding.is_some_and(|name| !body.contains(&name))
            && self.owning(inferred)
    }

    pub(in crate::names) fn diagnostic(
        &mut self,
        source: &Arc<Source>,
        inferred: &HashMap<u32, Take>,
    ) -> Option<Diagnostic> {
        let inferred_take = match &self.destination {
            Destination::Inferred(parameter) => Some(inferred.get(&parameter.start)?),
            _ => None,
        };
        if let Some(refusal) = self.refusal.take() {
            return Some(if let Some(take) = inferred_take {
                refusal.with_related("takes ownership", Span::new(source, take.at.clone()))
            } else {
                refusal
            });
        }
        let text = source.text();
        let spelling = |range: &Range<u32>| &text[range.start as usize..range.end as usize];
        let callee = spelling(&self.function).trim_end();
        let value = spelling(self.place.as_ref()?);
        let mut error = Diagnostic::error(
            "M3108",
            format!("Cannot pass {value} to {callee} without move"),
        )
        .at(Span::new(source, self.argument.clone()));
        let related = |label, at: &Range<u32>| (label, Span::new(source, at.clone()));
        let cause = match (&self.destination, inferred_take) {
            (Destination::Inferred(parameter), Some(take)) => {
                let name = spelling(parameter);
                error = error
                    .with_related("parameter", Span::new(source, parameter.clone()))
                    .with_related("takes ownership", Span::new(source, take.at.clone()));
                let verb = if take.returned { "returns" } else { "stores" };
                format!("The function takes ownership of {name} because it {verb} it.")
            }
            (Destination::Owned(parameter), _) => {
                let (label, at) = related("parameter", parameter);
                error = error.with_related(label, at);
                format!(
                    "The parameter owned {} takes ownership of its argument.",
                    spelling(parameter)
                )
            }
            (Destination::Field(field), _) => {
                let (label, at) = related("field", field);
                error = error.with_related(label, at);
                format!("The record stores the argument in {}.", spelling(field))
            }
            (Destination::Callable(callable), _) => {
                let (label, at) = related("callable", callable);
                error = error.with_related(label, at);
                "The callable type says that it takes ownership of this argument.".to_owned()
            }
            (Destination::Inferred(_), None) => return None,
        };
        let at = self.argument.start;
        let corrected = format!(
            "{}move {}",
            spelling(&(self.function.start..at)),
            spelling(&(at..self.end))
        );
        Some(error.with_cause(cause).with_edited_help(
            format!("Use {corrected} to transfer ownership of {value}."),
            vec![Edit {
                span: Span::new(source, at..at),
                text: "move ".into(),
            }],
        ))
    }
}
