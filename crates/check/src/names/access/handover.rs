//! Tie a missing `move` to its matched parameter or field and offer a source edit.

use super::{Copying, Dependency, Lowering, Note, Root, Use};
use crate::names::flow::{Exit, Graph, GraphEntry};
use report::{Diagnostic, Edit, Source, Span};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};
use syntax::{Node, NodeKind, Token};

/// A potentially owning call at a reachable evaluation point.
pub(in crate::names) struct Handover {
    pub(in crate::names) site: usize,
    pub(in crate::names) argument: Range<u32>,
    pub(super) function: Range<u32>,
    pub(super) end: u32,
    pub(super) place: Option<String>,
    pub(in crate::names) binding: Option<u32>,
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
        if destination.is_none() && callee.is_none() {
            return;
        }
        let Ok(ty) = self.body.type_state(argument).answer() else {
            return;
        };
        let copying = self.copying(ty);
        let copy = copying == Copying::Copy;
        if !copy {
            self.judged_arguments.insert(argument.id());
        }
        let conditional = matches!(
            super::super::unparenthesized(argument).kind(),
            NodeKind::Conditional | NodeKind::Match
        );
        for origin in self.origins(argument) {
            if let Root::Moved(given) = origin.root {
                for owner in self.origins(given) {
                    if owner.address().is_some() {
                        let site = if owner.chosen {
                            owner.site
                        } else {
                            super::super::unparenthesized(given)
                        };
                        self.effects
                            .notes
                            .insert(site.id(), Note::Call(base.range()));
                    }
                }
            }
            if copy {
                continue;
            }
            let site = if origin.chosen {
                origin.site
            } else {
                super::super::unparenthesized(argument)
            };
            let written = if conditional && origin.chosen {
                site.range()
            } else {
                argument.range()
            };
            if destination.is_some()
                && !matches!(role, Use::Inferred)
                && let Copying::Wait(module) = copying
            {
                self.waiting_take(site, written, module);
                continue;
            }
            if origin.gives() {
                continue;
            }
            self.effects.handover_sites.insert(site.id());
            if let Some(callee) = callee {
                self.effects
                    .dependencies
                    .entry(args.id())
                    .or_default()
                    .push((
                        site.id(),
                        Dependency {
                            callee,
                            argument: written.clone(),
                        },
                    ));
            }
            if let Some(destination) = destination.clone() {
                let place = origin.access_place(site, &written);
                let refusal = if let Some(place) = &place
                    && !origin.formed_slice
                {
                    self.handover_refusal(&origin, place, ty)
                } else {
                    self.unnamed_take(&origin, &written, ty, Use::Take)
                };
                let spelling = place.as_ref().filter(|_| !origin.formed_slice).map(|_| {
                    origin
                        .arm_spelling
                        .unwrap_or_else(|| self.text(&origin.written).to_owned())
                });
                self.effects
                    .handovers
                    .entry(args.id())
                    .or_default()
                    .push(Handover {
                        site: site.id(),
                        argument: written,
                        function: call.range().start..args.range().start,
                        end: args.range().end,
                        binding: place.as_ref().map(|place| place.variable.start),
                        place: spelling,
                        refusal,
                        destination,
                    });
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
                    .single_address(base)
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
        let value = self.place.as_deref()?;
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
