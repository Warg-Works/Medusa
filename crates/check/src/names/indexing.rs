//! Check collection indices, slice bounds and loop input types.

use super::{
    Body,
    arithmetic::{common_type, numeric},
    collections::generated_item,
    members::sequence_element,
    nodes,
    rules::Rule,
    tokens,
};
use crate::states::TypeState;
use crate::{
    has_syntax_error,
    inference::{Pending, Shape},
    numbers::float_max,
    scalar::Known,
    types::{TypeNames, ValueType, builtin_name, integer_layout as integer_type},
};
use report::{Diagnostic, Span};
use std::ops::Range;
use syntax::{Node, NodeKind};

pub(super) fn index_values(brackets: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    nodes(brackets).flat_map(|index| {
        let simple = (index.kind() != NodeKind::Range).then_some(index);
        let bounds = (index.kind() == NodeKind::Range).then_some(index);
        simple
            .into_iter()
            .chain(bounds.into_iter().flat_map(range_values))
    })
}

pub(super) fn range_values(range: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    nodes(range).filter_map(|part| {
        if part.kind() == NodeKind::Step {
            nodes(part).next()
        } else {
            Some(part)
        }
    })
}

/// An index failure belongs to either the receiver or a particular subexpression.
pub(super) struct IndexError {
    place: Option<Range<u32>>,
    message: String,
}

impl IndexError {
    fn at(node: Node<'_>, message: impl Into<String>) -> Self {
        Self {
            place: Some(node.range()),
            message: message.into(),
        }
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn project_open_index(
        &self,
        receiver: Pending,
        brackets: Node<'a>,
    ) -> Option<(TypeState, bool)> {
        let mut indices = nodes(brackets);
        let index = indices.next()?;
        if indices.next().is_some() || self.has_failure(index) {
            return None;
        }
        match self.inference.shape(receiver)? {
            Shape::Tuple(parts) => {
                let TypeState::Known(ty) = self.type_state(index) else {
                    return None;
                };
                let Known::Integer(value) = self.known_value(index)? else {
                    return None;
                };
                integer_type(&ty)?;
                let offset = usize::try_from(value.magnitude).ok()?;
                let offset = if value.negative {
                    parts.len().checked_sub(offset)?
                } else {
                    offset
                };
                Some((parts.get(offset)?.clone(), false))
            }
            Shape::Dict(key, value) if matches!(self.type_state(index), TypeState::Known(ty) if self.types.same(ty, *key)) => {
                Some((value.clone(), true))
            }
            _ => None,
        }
    }

    pub(super) fn check_index(
        &mut self,
        chain: Node<'a>,
        receiver: &ValueType,
        place: Range<u32>,
        brackets: Node<'a>,
        guard: bool,
    ) -> Option<ValueType> {
        if let Rule::Later(module) = self.operator_rule("[]", receiver, None, |base, _| {
            indexed_sequence_element(self.types, base).is_some()
                || self.is_tuple(base)
                || dictionary(self.types, base).is_some()
        }) {
            self.leave_to(chain, module);
            return None;
        }
        if self.type_view(receiver).wrapper.is_some() {
            self.index_error(
                place,
                format!(
                    "Cannot index a value of type {}",
                    self.types.display(receiver)
                ),
            );
            return None;
        }
        match self.index_result(receiver, brackets) {
            Ok(ty) => {
                if ty.is_none()
                    && let TypeState::Later(module) = self.first_later(nodes(brackets))
                {
                    self.leave_to(chain, module);
                }
                if guard
                    && !self.is_tuple(receiver)
                    && let Some(ty) = &ty
                {
                    self.guard_operation(brackets.range(), *ty);
                }
                ty
            }
            Err(error) => {
                self.index_error(error.place.unwrap_or(place), error.message);
                None
            }
        }
    }

    pub(super) fn index_result(
        &mut self,
        receiver: &ValueType,
        brackets: Node<'a>,
    ) -> Result<Option<ValueType>, IndexError> {
        if self.has_failure(brackets) || has_syntax_error(brackets, self.syntax_errors) {
            return Ok(None);
        }
        let dict = dictionary(self.types, receiver);
        let tuple = self.is_tuple(receiver);
        let sequence = indexed_sequence_element(self.types, receiver);
        if dict.is_none() && !tuple && sequence.is_none() {
            return if self.not_iterable(receiver)
                || generated_item(self.types, receiver).is_some()
                || *receiver == ValueType::STR
                || self.types.has_head(receiver, "set")
            {
                Err(IndexError {
                    place: None,
                    message: format!(
                        "Cannot index a value of type {}",
                        self.types.display(receiver)
                    ),
                })
            } else {
                // Other types (including tensors) are not checked here yet.
                Ok(None)
            };
        }
        let mut indices = nodes(brackets);
        let Some(index) = indices.next() else {
            return Err(IndexError::at(brackets, "Expected an index"));
        };
        if let Some(extra) = indices.next() {
            return Err(IndexError::at(extra, "Expected only one index"));
        }
        if let Some((key, element)) = dict {
            if index.kind() == NodeKind::Range {
                return Err(IndexError::at(
                    index,
                    format!(
                        "Expected a key of type {}, not a slice",
                        self.types.display(&key)
                    ),
                ));
            }
            let TypeState::Known(actual) = self.type_state(index) else {
                return Ok(Some(element));
            };
            if !self.types.same(actual, key) {
                return Err(IndexError::at(
                    index,
                    format!(
                        "Expected a key of type {}, found {}",
                        self.types.display(&key),
                        self.types.display(&actual)
                    ),
                ));
            }
            return Ok(Some(element));
        }
        if tuple {
            if index.kind() == NodeKind::Range {
                return Err(IndexError::at(
                    index,
                    "A tuple needs a known integer index, not a slice",
                ));
            }
            if !self.integer_index(index)? {
                return Ok(None);
            }
            let Some(Known::Integer(value)) = self.known_value(index) else {
                return Err(IndexError::at(index, "A tuple needs a known integer index"));
            };
            let element = usize::try_from(value.magnitude)
                .ok()
                .and_then(|offset| self.types.tuple_item(receiver, offset, value.negative));
            return element.map(Some).ok_or_else(|| {
                IndexError::at(
                    index,
                    format!("Index is outside {}", self.types.display(receiver)),
                )
            });
        }
        let element = sequence.expect("sequence, tuple or dictionary");
        if index.kind() == NodeKind::Range {
            Ok(self
                .check_range_inputs(index)
                .then(|| sequence_index_type(self.types, element, index)))
        } else {
            self.integer_index(index)?;
            Ok(Some(sequence_index_type(self.types, element, index)))
        }
    }

    fn integer_index(&self, node: Node<'_>) -> Result<bool, IndexError> {
        let TypeState::Known(ty) = self.type_state(node) else {
            return Ok(false);
        };
        if integer_type(&ty).is_some() {
            Ok(true)
        } else {
            Err(IndexError::at(
                node,
                format!(
                    "Expected an integer index, found {}",
                    self.types.display(&ty)
                ),
            ))
        }
    }

    pub(super) fn iterable_element(&mut self, iterable: Node<'a>) -> Result<Option<ValueType>, ()> {
        if self.has_failure(iterable) {
            return Err(());
        }
        if iterable.kind() == NodeKind::Range {
            return Ok(self
                .check_range_inputs(iterable)
                .then(|| self.range_counter(iterable))
                .flatten());
        }
        let TypeState::Known(ty) = self.type_state(iterable) else {
            return Ok(None);
        };
        let rule = self.type_rule(&ty, true, |base| {
            iterable_item(self.types, base).is_some() || self.component_iterates(base)
        });
        match rule {
            Rule::Later(module) => {
                self.leave_to(iterable, module);
                Ok(None)
            }
            Rule::Local if self.component_iterates(&ty) => {
                self.leave_to(iterable, "M10");
                Ok(None)
            }
            Rule::Refused if self.not_iterable(&ty) || self.type_view(&ty).wrapper.is_some() => {
                self.index_error(
                    iterable.range(),
                    format!("Cannot iterate a value of type {}", self.types.display(&ty)),
                );
                Err(())
            }
            _ => Ok(iterable_item(self.types, &ty)),
        }
    }

    fn component_iterates(&self, ty: &ValueType) -> bool {
        self.types.is_component(ty)
            && (self.records.has_method(ty, "iter") || self.records.has_method(ty, "next"))
    }

    fn is_tuple(&self, ty: &ValueType) -> bool {
        self.types.is_interned_tuple(ty)
    }

    fn not_iterable(&self, ty: &ValueType) -> bool {
        numeric(ty)
            || matches!(*ty, ValueType::BOOL | ValueType::CHAR | ValueType::UNIT)
            || super::calls::callable_result(self.types, ty).is_some()
            || self.records.has_type(ty)
            || self.types.with_name(ty, |name| self.types.is_nominal(name)) == Some(true)
            || self.types.has_head(ty, "result")
            || self.is_tuple(ty)
    }

    /// The integer and step rules apply to both loops and slices.
    fn check_range_inputs(&mut self, range: Node<'a>) -> bool {
        if has_syntax_error(range, self.syntax_errors)
            || range_values(range).any(|part| self.has_failure(part))
        {
            self.mark_failed(range);
            return false;
        }
        if let TypeState::Later(module) = self.first_later(range_values(range)) {
            self.leave_to(range, module);
            return false;
        }
        for part in nodes(range) {
            let step = part.kind() == NodeKind::Step;
            let Some(value) = (if step { nodes(part).next() } else { Some(part) }) else {
                self.mark_failed(range);
                return false;
            };
            if !self.range_integer(value, step) {
                self.mark_failed(range);
                return false;
            }
            if step
                && matches!(self.known_value(value), Some(Known::Integer(n)) if n.magnitude == 0)
            {
                self.index_error(
                    value.range(),
                    "The step of a range must not be 0".to_owned(),
                );
                self.mark_failed(range);
                return false;
            }
        }
        true
    }

    fn range_counter(&mut self, range: Node<'a>) -> Option<ValueType> {
        let mut bounds = nodes(range).filter(|part| part.kind() != NodeKind::Step);
        let (lower, upper) = (bounds.next()?, bounds.next()?);
        let (TypeState::Known(a), TypeState::Known(b)) =
            (self.type_state(lower), self.type_state(upper))
        else {
            return None;
        };
        let counter = match (
            self.literals.untyped(lower).is_some(),
            self.literals.untyped(upper).is_some(),
        ) {
            (true, false) => self.literal_context(lower, Some(&b)).then_some(b),
            (false, true) => self.literal_context(upper, Some(&a)).then_some(a),
            (true, true) => (self.literal_context(lower, None)
                && self.literal_context(upper, None))
            .then_some(a),
            (false, false) => common_type(&a, &b).or_else(|| {
                let operator = tokens(range).find(|token| matches!(token.text(), "to" | "to+"))?;
                self.promotion_error("Adding", operator, Some(lower), upper, &a, &b);
                None
            }),
        };
        if counter.is_none() {
            self.mark_failed(range);
        }
        counter
    }

    fn range_integer(&mut self, value: Node<'a>, step: bool) -> bool {
        let TypeState::Known(ty) = self.type_state(value) else {
            return false;
        };
        let integer = integer_type(&ty);
        if integer.is_some_and(|(signed, _)| signed || !step) {
            return true;
        }
        let kind = if !step {
            "integer bounds"
        } else if integer.is_some() {
            "a signed integer step"
        } else {
            "an integer step"
        };
        let mut error = Diagnostic::error(
            "M2018",
            format!("A range needs {kind}, found {}", self.types.display(&ty)),
        )
        .at(Span::new(self.source, value.range()));
        if float_max(builtin_name(&ty)).is_some() {
            error = error.with_help("Use linspace for floating values.");
        }
        self.checked.diagnostics.push(error);
        self.mark_failed(value);
        false
    }

    pub(super) fn index_error(&mut self, place: Range<u32>, message: String) {
        self.checked
            .diagnostics
            .push(Diagnostic::error("M2018", message).at(Span::new(self.source, place)));
    }
}

fn iterable_item(types: &TypeNames<'_>, ty: &ValueType) -> Option<ValueType> {
    match *ty {
        ValueType::STR => Some(ValueType::CHAR),
        ValueType::BYTES => Some(ValueType::U8),
        _ => sequence_element(types, ty)
            .or_else(|| generated_item(types, ty))
            .or_else(|| types.applied_part(ty, "set", 0))
            .or_else(|| dictionary(types, ty).map(|(key, _)| key)),
    }
}

/// Context for a parallel right-hand side, before its target index is evaluated.
pub(super) fn index_context(
    types: &TypeNames<'_>,
    receiver: &ValueType,
    brackets: Node<'_>,
) -> Option<ValueType> {
    let mut indices = nodes(brackets);
    let index = indices.next()?;
    if indices.next().is_some() {
        return None;
    }
    if let Some((_, item)) = dictionary(types, receiver) {
        return (index.kind() != NodeKind::Range).then_some(item);
    }
    Some(sequence_index_type(
        types,
        indexed_sequence_element(types, receiver)?,
        index,
    ))
}

fn indexed_sequence_element(types: &TypeNames<'_>, ty: &ValueType) -> Option<ValueType> {
    sequence_element(types, ty).or_else(|| (*ty == ValueType::BYTES).then_some(ValueType::U8))
}

fn sequence_index_type(types: &TypeNames<'_>, element: ValueType, index: Node<'_>) -> ValueType {
    if index.kind() == NodeKind::Range {
        types.apply("slice", [element])
    } else {
        element
    }
}

pub(super) fn dictionary(types: &TypeNames<'_>, ty: &ValueType) -> Option<(ValueType, ValueType)> {
    types.dictionary_parts(ty)
}
