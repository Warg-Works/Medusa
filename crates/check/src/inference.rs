//! Solve element types for empty lists using evidence from their lexical body.

use crate::types::ValueType;
use crate::{
    Checked,
    numbers::{Number, integer_type},
};
use report::{Diagnostic, Source, Span};
use std::{collections::VecDeque, ops::Range, sync::Arc};
use syntax::{Node, Token};

/// An unresolved type, either the list itself or one element read from it.
#[derive(Clone, Copy)]
pub(super) struct Pending {
    index: usize,
    element: bool,
}

impl Pending {
    pub(super) fn element(self) -> Option<Self> {
        (!self.element).then_some(Self {
            element: true,
            ..self
        })
    }
}

/// One body-local type variable and the source occurrences that depend on it.
struct Variable<'a> {
    name: Token<'a>,
    evidence: Option<Evidence>,
    failed: bool,
    occurrences: Vec<(Pending, Range<u32>)>,
}

/// An element's type, its shared list spelling and the first evidence for it.
struct Evidence {
    element: ValueType,
    list: ValueType,
    place: Range<u32>,
}

impl Evidence {
    fn projected(&self, pending: Pending) -> &ValueType {
        if pending.element {
            &self.element
        } else {
            &self.list
        }
    }
}

/// An append whose argument also depends on an unresolved type.
#[derive(Clone, Copy)]
struct Dependency<'a> {
    receiver: Pending,
    argument: Pending,
    site: Node<'a>,
}

/// Open element types with independent identity for each inferred list.
pub(super) struct Inference<'a> {
    variables: Vec<Variable<'a>>,
    dependencies: Vec<Dependency<'a>>,
}

impl<'a> Inference<'a> {
    pub(super) fn new() -> Self {
        Self {
            variables: Vec::new(),
            dependencies: Vec::new(),
        }
    }

    pub(super) fn empty_list(&mut self, name: Token<'a>) -> Pending {
        let index = self.variables.len();
        self.variables.push(Variable {
            name,
            evidence: None,
            failed: false,
            occurrences: Vec::new(),
        });
        Pending {
            index,
            element: false,
        }
    }

    pub(super) fn observe(&mut self, pending: Pending, place: Range<u32>) {
        self.variables[pending.index]
            .occurrences
            .push((pending, place));
    }

    pub(super) fn known(&self, pending: Pending) -> Option<ValueType> {
        let var = &self.variables[pending.index];
        let evidence = var.evidence.as_ref()?;
        (!var.failed).then(|| evidence.projected(pending).clone())
    }

    pub(super) fn evidence_place(&self, pending: Pending) -> Option<Range<u32>> {
        self.variables[pending.index]
            .evidence
            .as_ref()
            .map(|evidence| evidence.place.clone())
    }

    pub(super) fn depend(&mut self, receiver: Pending, argument: Pending, site: Node<'a>) {
        if !receiver.element {
            self.dependencies.push(Dependency {
                receiver,
                argument,
                site,
            });
        }
    }

    pub(super) fn constrain(
        &mut self,
        pending: Pending,
        evidence: Node<'_>,
        ty: Option<ValueType>,
        failed: bool,
        source: &Arc<Source>,
        checked: &mut Checked,
    ) {
        if pending.element {
            return;
        }
        let var = &mut self.variables[pending.index];
        var.failed |= failed;
        if var.failed {
            return;
        }
        let Some(ty) = ty else {
            return;
        };
        if let Some(first) = &var.evidence {
            if first.element != ty && !fits_integer_literal(evidence, &first.element) {
                var.failed = true;
                checked.diagnostics.push(
                    Diagnostic::error(
                        "M2008",
                        format!(
                            "Element of {} has type {ty}, expected {}",
                            var.name.text(),
                            first.element
                        ),
                    )
                    .at(Span::new(source, evidence.range()))
                    .with_related(
                        "Element type inferred here",
                        Span::new(source, first.place.clone()),
                    ),
                );
            }
        } else {
            var.evidence = Some(Evidence {
                list: format!("list[{ty}]").into(),
                element: ty,
                place: evidence.range(),
            });
        }
    }

    fn settle_dependencies(&mut self, source: &Arc<Source>, checked: &mut Checked) {
        let mut edges = vec![Vec::new(); self.variables.len()];
        for &edge in &self.dependencies {
            edges[edge.argument.index].push(edge);
        }
        let mut ready: VecDeque<_> = (0..self.variables.len())
            .filter(|&index| self.state(index) != (false, false))
            .collect();
        while let Some(index) = ready.pop_front() {
            for &edge in &edges[index] {
                let ty = self.known(edge.argument);
                let failed = self.variables[index].failed;
                let destination = edge.receiver.index;
                let state = self.state(destination);
                self.constrain(edge.receiver, edge.site, ty, failed, source, checked);
                if self.state(destination) != state {
                    ready.push_back(destination);
                }
            }
        }
    }

    fn state(&self, index: usize) -> (bool, bool) {
        let var = &self.variables[index];
        (var.evidence.is_some(), var.failed)
    }

    pub(super) fn publish(mut self, source: &Arc<Source>, checked: &mut Checked) {
        self.settle_dependencies(source, checked);
        for var in self.variables {
            if var.failed {
                continue;
            }
            if let Some(evidence) = var.evidence {
                for (pending, span) in var.occurrences {
                    checked
                        .occurrences
                        .record(span, evidence.projected(pending).clone());
                }
            } else {
                checked.diagnostics.push(
                    Diagnostic::error(
                        "M2007",
                        format!("Cannot infer the element type of {}", var.name.text()),
                    )
                    .at(Span::new(source, var.name.range()))
                    .with_help("Add an element type annotation, such as list[int]."),
                );
            }
        }
    }
}

pub(super) fn fits_integer_literal(node: Node<'_>, ty: &str) -> bool {
    integer_type(ty).is_some()
        && Number::from_literal(node).is_some_and(|number| number.fits(ty) == Some(true))
}
