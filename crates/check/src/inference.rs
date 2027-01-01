//! Resolve empty-list types and the operations waiting for their elements.

use crate::types::ValueType;
use crate::{
    Checked,
    numbers::{Number, integer_type},
};
use report::{Diagnostic, Source, Span};
use std::{collections::VecDeque, ops::Range, sync::Arc};
use syntax::{Node, Token};

/// An unresolved type, either the list itself or one element read from it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Pending {
    index: usize,
    element: bool,
}

/// One body-local type variable, the work it unblocks and its source occurrences.
struct Variable<'a> {
    kind: VariableKind<'a>,
    failed: bool,
    reported: bool,
    occurrences: Vec<(Pending, Range<u32>)>,
    waiting: Vec<Ready<'a>>,
}

/// List types may get evidence from several appends. An operation is typed once.
enum VariableKind<'a> {
    List {
        name: Token<'a>,
        evidence: Option<Evidence>,
    },
    Operation(Option<ValueType>),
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

/// Work to revisit when one input either settles or fails.
#[derive(Clone, Copy)]
pub(super) enum Ready<'a> {
    Append {
        receiver: Pending,
        argument: Pending,
        site: Node<'a>,
    },
    Operation {
        input: Pending,
        output: Pending,
    },
}

/// Open element types with independent identity for each inferred list.
pub(super) struct Inference<'a> {
    variables: Vec<Variable<'a>>,
    ready: VecDeque<Ready<'a>>,
}

impl<'a> Inference<'a> {
    pub(super) fn new() -> Self {
        Self {
            variables: Vec::new(),
            ready: VecDeque::new(),
        }
    }

    pub(super) fn empty_list(&mut self, name: Token<'a>) -> Pending {
        self.variable(VariableKind::List {
            name,
            evidence: None,
        })
    }

    pub(super) fn operation(&mut self) -> Pending {
        self.variable(VariableKind::Operation(None))
    }

    fn variable(&mut self, kind: VariableKind<'a>) -> Pending {
        let index = self.variables.len();
        self.variables.push(Variable {
            kind,
            failed: false,
            reported: false,
            occurrences: Vec::new(),
            waiting: Vec::new(),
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
        self.variables[pending.index].known(pending).cloned()
    }

    pub(super) fn failed(&self, pending: Pending) -> bool {
        self.variables[pending.index].failed
    }

    pub(super) fn element(&self, pending: Pending) -> Option<Pending> {
        (!pending.element
            && matches!(
                self.variables[pending.index].kind,
                VariableKind::List { .. }
            ))
        .then_some(Pending {
            element: true,
            ..pending
        })
    }

    pub(super) fn evidence_place(&self, pending: Pending) -> Option<Range<u32>> {
        match &self.variables[pending.index].kind {
            VariableKind::List { evidence, .. } => {
                evidence.as_ref().map(|evidence| evidence.place.clone())
            }
            VariableKind::Operation(_) => None,
        }
    }

    pub(super) fn is_open_list(&self, pending: Pending) -> bool {
        self.element(pending).is_some() && self.known(pending).is_none() && !self.failed(pending)
    }

    pub(super) fn give_element(&mut self, pending: Pending, element: ValueType, place: Range<u32>) {
        if !self.is_open_list(pending) {
            return;
        }
        let VariableKind::List { evidence, .. } = &mut self.variables[pending.index].kind else {
            unreachable!("an open list has an element");
        };
        *evidence = Some(Evidence {
            list: format!("list[{element}]").into(),
            element,
            place,
        });
        self.release(pending);
    }

    pub(super) fn report_type_error(&mut self, pending: Pending) {
        self.variables[pending.index].reported = true;
    }

    pub(super) fn depend(&mut self, receiver: Pending, argument: Pending, site: Node<'a>) {
        if self.element(receiver).is_some() {
            self.wait_for(
                argument,
                Ready::Append {
                    receiver,
                    argument,
                    site,
                },
            );
        }
    }

    pub(super) fn wait_for(&mut self, input: Pending, work: Ready<'a>) {
        if self.known(input).is_some() || self.failed(input) {
            self.ready.push_back(work);
        } else {
            self.variables[input.index].waiting.push(work);
        }
    }

    pub(super) fn next(&mut self) -> Option<Ready<'a>> {
        self.ready.pop_front()
    }

    fn release(&mut self, pending: Pending) {
        self.ready
            .extend(self.variables[pending.index].waiting.drain(..));
    }

    pub(super) fn resolve(&mut self, pending: Pending, ty: Option<ValueType>) {
        let var = &mut self.variables[pending.index];
        if let VariableKind::Operation(result) = &mut var.kind {
            var.failed = ty.is_none();
            *result = ty;
            self.release(pending);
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
        if var.failed {
            return;
        }
        let VariableKind::List {
            name,
            evidence: first,
        } = &mut var.kind
        else {
            return;
        };
        if failed {
            var.failed = true;
            self.release(pending);
            return;
        }
        let Some(ty) = ty else {
            return;
        };
        if let Some(first) = first {
            if first.element != ty && !fits_integer_literal(evidence, &first.element) {
                var.failed = true;
                checked.diagnostics.push(
                    Diagnostic::error(
                        "M2008",
                        format!(
                            "Element of {} has type {ty}, expected {}",
                            name.text(),
                            first.element
                        ),
                    )
                    .at(Span::new(source, evidence.range()))
                    .with_related(
                        "Element type inferred here",
                        Span::new(source, first.place.clone()),
                    ),
                );
                self.release(pending);
            }
        } else {
            self.give_element(pending, ty, evidence.range());
        }
    }

    pub(super) fn publish(&self, source: &Arc<Source>, checked: &mut Checked) {
        for var in &self.variables {
            if var.failed {
                continue;
            }
            if !var.reported
                && let VariableKind::List {
                    name,
                    evidence: None,
                } = var.kind
            {
                checked.diagnostics.push(
                    Diagnostic::error(
                        "M2007",
                        format!("Cannot infer the element type of {}", name.text()),
                    )
                    .at(Span::new(source, name.range()))
                    .with_help("Add an element type annotation, such as list[int]."),
                );
            }
            for (pending, span) in &var.occurrences {
                if let Some(ty) = var.known(*pending) {
                    checked.occurrences.record(span.clone(), ty.clone());
                }
            }
        }
    }
}

impl Variable<'_> {
    fn known(&self, pending: Pending) -> Option<&ValueType> {
        if self.failed {
            return None;
        }
        match &self.kind {
            VariableKind::List { evidence, .. } => Some(evidence.as_ref()?.projected(pending)),
            VariableKind::Operation(ty) => ty.as_ref(),
        }
    }
}

pub(super) fn fits_integer_literal(node: Node<'_>, ty: &str) -> bool {
    integer_type(ty).is_some()
        && Number::from_literal(node).is_some_and(|number| number.fits(ty) == Some(true))
}
