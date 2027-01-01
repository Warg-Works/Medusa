//! Check collection indices, slice bounds and loop input types.

use super::{
    Body,
    arithmetic::numeric,
    calls::top_level,
    collections::{generated_item, tuple_items},
    members::sequence_element,
    nodes,
    rules::Rule,
};
use crate::states::TypeState;
use crate::{
    has_syntax_error,
    inference::{Pending, Shape},
    numbers::integer_type,
    scalar::Known,
    types::ValueType,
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
            .chain(bounds.into_iter().flat_map(nodes).filter_map(|bound| {
                if bound.kind() == NodeKind::Step {
                    nodes(bound).next()
                } else {
                    Some(bound)
                }
            }))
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
                let Some(Known::Integer(value)) = self.known_value(index) else {
                    return None;
                };
                if integer_type(&ty).is_none() {
                    return None;
                }
                let offset = usize::try_from(value.magnitude).ok()?;
                let offset = if value.negative {
                    parts.len().checked_sub(offset)?
                } else {
                    offset
                };
                Some((parts.get(offset)?.clone(), false))
            }
            Shape::Dict(key, value) if matches!(self.type_state(index), TypeState::Known(ty) if ty == *key) => {
                Some((value.clone(), true))
            }
            _ => None,
        }
    }

    pub(super) fn check_index(
        &mut self,
        chain: Node<'a>,
        receiver: &str,
        place: Range<u32>,
        brackets: Node<'_>,
        guard: bool,
    ) -> Option<ValueType> {
        if let Rule::Later(module) = self.operator_rule("[]", receiver, Some(""), |base, _| {
            indexed_sequence_element(base).is_some()
                || self.is_tuple(base)
                || dictionary(base).is_some()
        }) {
            self.leave_to(chain, module);
            return None;
        }
        if self.type_view(receiver).wrapper.is_some() {
            self.index_error(place, format!("Cannot index a value of type {receiver}"));
            return None;
        }
        match self.index_result(receiver, brackets) {
            Ok(ty) => {
                if guard
                    && !self.is_tuple(receiver)
                    && let Some(ty) = &ty
                {
                    self.guard_operation(brackets.range(), ty.clone());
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
        &self,
        receiver: &str,
        brackets: Node<'_>,
    ) -> Result<Option<ValueType>, IndexError> {
        if self.has_failure(brackets) || has_syntax_error(brackets, self.syntax_errors) {
            return Ok(None);
        }
        let dict = dictionary(receiver);
        let tuple = self.is_tuple(receiver);
        let sequence = indexed_sequence_element(receiver);
        if dict.is_none() && !tuple && sequence.is_none() {
            return if self.not_iterable(receiver)
                || generated_item(receiver).is_some()
                || receiver == "str"
                || receiver.starts_with("set[")
            {
                Err(IndexError {
                    place: None,
                    message: format!("Cannot index a value of type {receiver}"),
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
                    format!("Expected a key of type {key}, not a slice"),
                ));
            }
            let TypeState::Known(actual) = self.type_state(index) else {
                return Ok(Some(element.into()));
            };
            if actual.as_ref() != key {
                return Err(IndexError::at(
                    index,
                    format!("Expected a key of type {key}, found {actual}"),
                ));
            }
            return Ok(Some(element.into()));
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
            let element = usize::try_from(value.magnitude).ok().and_then(|offset| {
                self.types
                    .tuple_item(receiver, offset, value.negative)
                    .or_else(|| {
                        // Inferred tuples may still be stored by spelling.
                        let mut items = tuple_items(receiver)?;
                        let position = if value.negative {
                            tuple_items(receiver)?.count().checked_sub(offset)?
                        } else {
                            offset
                        };
                        items.nth(position).map(ValueType::from)
                    })
            });
            return element
                .map(Some)
                .ok_or_else(|| IndexError::at(index, format!("Index is outside {receiver}")));
        }
        let element = sequence.expect("sequence, tuple or dictionary");
        if index.kind() == NodeKind::Range {
            for bound in nodes(index) {
                let value = if bound.kind() == NodeKind::Step {
                    let Some(value) = nodes(bound).next() else {
                        return Ok(None);
                    };
                    value
                } else {
                    bound
                };
                self.integer_index(value)?;
            }
            Ok(Some(sequence_index_type(element, index)))
        } else {
            self.integer_index(index)?;
            Ok(Some(sequence_index_type(element, index)))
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
                format!("Expected an integer index, found {ty}"),
            ))
        }
    }

    pub(super) fn iterable_element(&mut self, iterable: Node<'a>) -> Result<Option<ValueType>, ()> {
        if self.has_failure(iterable) {
            return Err(());
        }
        if iterable.kind() == NodeKind::Range {
            return Ok(Some("i64".into()));
        }
        let TypeState::Known(ty) = self.type_state(iterable) else {
            return Ok(None);
        };
        let rule = self.type_rule(&ty, true, |base| {
            iterable_item(base).is_some() || self.component_iterates(base)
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
                    format!("Cannot iterate a value of type {ty}"),
                );
                Err(())
            }
            _ => Ok(iterable_item(&ty).map(ValueType::from)),
        }
    }

    fn component_iterates(&self, ty: &str) -> bool {
        self.types.is_component(ty)
            && (self.records.has_method(ty, "iter") || self.records.has_method(ty, "next"))
    }

    fn is_tuple(&self, ty: &str) -> bool {
        self.types.is_interned_tuple(ty) || tuple_items(ty).is_some()
    }

    fn not_iterable(&self, ty: &str) -> bool {
        numeric(ty)
            || matches!(ty, "bool" | "char" | "unit")
            || super::calls::callable_parts(ty).is_some()
            || self.records.has_type(ty)
            || self.types.is_nominal(ty)
            || ty.starts_with("result[")
            || self.is_tuple(ty)
    }

    pub(super) fn index_error(&mut self, place: Range<u32>, message: String) {
        self.checked
            .diagnostics
            .push(Diagnostic::error("M2018", message).at(Span::new(self.source, place)));
    }
}

fn iterable_item(ty: &str) -> Option<&str> {
    match ty {
        "str" => Some("char"),
        "bytes" => Some("u8"),
        ty => sequence_element(ty)
            .or_else(|| generated_item(ty))
            .or_else(|| ty.strip_prefix("set[")?.strip_suffix(']'))
            .or_else(|| dictionary(ty).map(|(key, _)| key)),
    }
}

/// Context for a parallel right-hand side, before its target index is evaluated.
pub(super) fn index_context(receiver: &str, brackets: Node<'_>) -> Option<ValueType> {
    let mut indices = nodes(brackets);
    let index = indices.next()?;
    if indices.next().is_some() {
        return None;
    }
    if let Some((_, item)) = dictionary(receiver) {
        return (index.kind() != NodeKind::Range).then(|| item.into());
    }
    Some(sequence_index_type(
        indexed_sequence_element(receiver)?,
        index,
    ))
}

fn indexed_sequence_element(ty: &str) -> Option<&str> {
    sequence_element(ty).or((ty == "bytes").then_some("u8"))
}

fn sequence_index_type(element: &str, index: Node<'_>) -> ValueType {
    if index.kind() == NodeKind::Range {
        format!("slice[{element}]").into()
    } else {
        element.into()
    }
}

pub(super) fn dictionary(ty: &str) -> Option<(&str, &str)> {
    let mut args = top_level(ty.strip_prefix("dict[")?.strip_suffix(']')?, ',');
    Some((args.next()?.trim(), args.next()?.trim()))
}
