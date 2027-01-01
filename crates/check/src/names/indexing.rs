//! Check collection indices, slice bounds and loop input types.

use super::{
    Body,
    arithmetic::numeric,
    calls::top_level,
    collections::{generated_item, tuple_items},
    members::sequence_element,
    nodes,
};
use crate::{has_syntax_error, numbers::integer_type, scalar::Known, types::ValueType};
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

impl Body<'_, '_> {
    pub(super) fn check_index(
        &mut self,
        receiver: &str,
        place: Range<u32>,
        brackets: Node<'_>,
    ) -> Option<ValueType> {
        match self.index_result(receiver, brackets) {
            Ok(ty) => ty,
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
        if self.failed.contains(&brackets.id()) || has_syntax_error(brackets, self.syntax_errors) {
            return Ok(None);
        }
        let dict = dictionary(receiver);
        let tuple = tuple_items(receiver);
        let sequence = indexed_sequence_element(receiver);
        if dict.is_none() && tuple.is_none() && sequence.is_none() {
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
            let Some(actual) = self.expression_type(index) else {
                return Ok(None);
            };
            if actual.as_ref() != key {
                return Err(IndexError::at(
                    index,
                    format!("Expected a key of type {key}, found {actual}"),
                ));
            }
            return Ok(Some(element.into()));
        }
        if let Some(mut items) = tuple {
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
                if value.negative {
                    let len = items.count();
                    tuple_items(receiver)?.nth(len.checked_sub(offset)?)
                } else {
                    items.nth(offset)
                }
            });
            return element
                .map(|ty| Some(ty.into()))
                .ok_or_else(|| IndexError::at(index, format!("Index is outside {receiver}")));
        }
        let element = sequence.expect("sequence, tuple or dictionary");
        if index.kind() == NodeKind::Range {
            let mut typed = true;
            for bound in nodes(index) {
                let value = if bound.kind() == NodeKind::Step {
                    let Some(value) = nodes(bound).next() else {
                        return Ok(None);
                    };
                    value
                } else {
                    bound
                };
                typed &= self.integer_index(value)?;
            }
            Ok(typed.then(|| sequence_index_type(element, index)))
        } else {
            Ok(self
                .integer_index(index)?
                .then(|| sequence_index_type(element, index)))
        }
    }

    fn integer_index(&self, node: Node<'_>) -> Result<bool, IndexError> {
        let Some(ty) = self.expression_type(node) else {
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

    pub(super) fn iterable_element(&mut self, iterable: Node<'_>) -> Result<Option<ValueType>, ()> {
        if self.failed.contains(&iterable.id()) {
            return Err(());
        }
        if iterable.kind() == NodeKind::Range {
            return Ok(Some("i64".into()));
        }
        let Some(ty) = self.expression_type(iterable) else {
            return Ok(None);
        };
        let element = match ty.as_ref() {
            "str" => Some("char"),
            "bytes" => Some("u8"),
            ty => sequence_element(ty)
                .or_else(|| generated_item(ty))
                .or_else(|| ty.strip_prefix("set[")?.strip_suffix(']'))
                .or_else(|| dictionary(ty).map(|(key, _)| key)),
        };
        if element.is_none() && self.not_iterable(&ty) {
            self.index_error(
                iterable.range(),
                format!("Cannot iterate a value of type {ty}"),
            );
            return Err(());
        }
        Ok(element.map(ValueType::from))
    }

    fn not_iterable(&self, ty: &str) -> bool {
        numeric(ty)
            || matches!(ty, "bool" | "char" | "unit")
            || super::calls::callable_parts(ty).is_some()
            || self.records.has_type(ty)
            || self.types.is_distinct(ty)
    }

    fn index_error(&mut self, place: Range<u32>, message: String) {
        self.checked
            .diagnostics
            .push(Diagnostic::error("M2018", message).at(Span::new(self.source, place)));
    }
}

/// Context for a parallel right-hand side, before its target index is evaluated.
pub(super) fn index_context(receiver: &str, brackets: Node<'_>) -> Option<ValueType> {
    let mut indices = nodes(brackets);
    let index = indices.next()?;
    if indices.next().is_some() {
        return None;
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
