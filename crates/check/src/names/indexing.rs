//! Check collection indices, slice bounds and loop input types.

use super::{
    Body,
    arithmetic::{common_type, numeric},
    collections::generated_item,
    deferred::MessageType,
    members::sequence_element,
    nodes,
    rules::Rule,
    tokens,
};
use crate::states::{CheckResult, Failure, Stop, TypeState};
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
        let bounds = as_range(index);
        bounds
            .is_none()
            .then_some(index)
            .into_iter()
            .chain(bounds.into_iter().flat_map(range_values))
    })
}

/// Parentheses around a whole range do not change how it is used.
pub(super) fn as_range(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() == NodeKind::Paren {
        node = nodes(node).next()?;
    }
    (node.kind() == NodeKind::Range).then_some(node)
}

fn range_values(range: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    nodes(range).filter_map(|part| {
        if part.kind() == NodeKind::Step {
            nodes(part).next()
        } else {
            Some(part)
        }
    })
}

/// An index failure belongs to either the receiver or a particular subexpression.
struct IndexError {
    place: Option<Range<u32>>,
    message: IndexMessage,
}

/// The wording is either complete or needs the final type of the index.
enum IndexMessage {
    Plain(String),
    WrongIndex(Option<ValueType>, MessageType),
}

impl IndexError {
    fn at(node: Node<'_>, message: impl Into<String>) -> Self {
        Self {
            place: Some(node.range()),
            message: IndexMessage::Plain(message.into()),
        }
    }

    fn wrong_index(node: Node<'_>, key: Option<ValueType>, actual: MessageType) -> Self {
        Self {
            place: Some(node.range()),
            message: IndexMessage::WrongIndex(key, actual),
        }
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn open_index_refused(
        &self,
        receiver: ValueType,
        brackets: Node<'_>,
        value: Node<'_>,
    ) -> bool {
        let Some((_, shape)) = self.open_list_shape(value) else {
            return false;
        };
        if let Some((key, _)) = dictionary(self.types, &receiver) {
            return nodes(brackets).any(|index| as_range(index).is_some())
                || !self.types.parts_can_match(key, shape);
        }
        self.is_tuple(&receiver)
            || indexed_sequence_element(self.types, &receiver).is_some()
            || self.indexes_nothing(receiver)
    }

    fn index_rule(&self, receiver: &ValueType) -> Rule {
        self.operator_rule("[]", receiver, None, |base, _| {
            indexed_sequence_element(self.types, base).is_some()
                || self.is_tuple(base)
                || dictionary(self.types, base).is_some()
        })
    }

    /// For a type that is no dictionary, tuple or sequence: whether the type itself is
    /// refused, so that no index has to be known first.
    fn indexes_nothing(&self, receiver: ValueType) -> bool {
        !self.types.has_packed_items(receiver)
            && !matches!(self.index_rule(&receiver), Rule::Later(_))
            && (self.type_view(&receiver).wrapper.is_some() || self.refuses_every_index(&receiver))
    }

    /// For a type that is no dictionary, tuple or sequence.
    fn refuses_every_index(&self, receiver: &ValueType) -> bool {
        self.not_iterable(receiver)
            || generated_item(self.types, receiver).is_some()
            || *receiver == ValueType::STR
            || self.types.has_head(receiver, "set")
    }

    pub(super) fn project_open_index(
        &mut self,
        receiver: Pending,
        brackets: Node<'a>,
    ) -> Option<(TypeState, bool)> {
        let mut indices = nodes(brackets);
        let index = indices.next()?;
        if indices.next().is_some()
            || self.has_failure(index)
            || has_syntax_error(brackets, self.syntax_errors)
        {
            return None;
        }
        if as_range(index).is_none() {
            match self.type_state(index) {
                TypeState::Known(key) => {
                    if let Some(slot) = self.inference.dictionary_slot(receiver, key, index.range())
                    {
                        return Some((TypeState::Open(slot), true));
                    }
                }
                TypeState::Open(index_type) => {
                    self.inference
                        .wait_for_dictionary_key(receiver, index_type, index.range());
                }
                _ => {}
            }
        }
        self.inference.partial_type(receiver)?;
        if let Some(item) = self
            .inference
            .stored_element(receiver)
            .or_else(|| self.inference.element(receiver))
            && matches!(self.type_state(index), TypeState::Known(ty) if integer_type(&ty).is_some())
        {
            return Some((TypeState::Open(item), true));
        }
        let integer =
            matches!(self.type_state(index), TypeState::Known(ty) if integer_type(&ty).is_some());
        match self.inference.shape(receiver)? {
            Shape::Slice(item, _) if integer => Some((item.clone(), true)),
            Shape::Items("list", parts, true) if integer => Some((parts.first()?.clone(), true)),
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
            Shape::Dict(key, value, true) if matches!(self.type_state(index), TypeState::Known(ty) if self.types.same(ty, *key)) => {
                Some((value.clone(), true))
            }
            _ => None,
        }
    }

    /// Preserve the item link after the slice bounds have been checked.
    pub(super) fn open_slice(
        &mut self,
        input: Pending,
        brackets: Node<'a>,
        reachable: bool,
    ) -> Option<Pending> {
        let item = self.inference.read_element(input)?;
        let result = self.defer([item], move |body| {
            let ty = body.inference.known(item).ok_or(Stop::Missing)?;
            let slice = body.types.apply("slice", [ty]);
            if reachable {
                body.guard_operation(brackets.range(), slice);
            }
            Ok(slice)
        });
        self.inference
            .remember_shape(result, Shape::Slice(TypeState::Open(item), input));
        Some(result)
    }

    pub(super) fn check_index(
        &mut self,
        chain: Node<'a>,
        receiver: &ValueType,
        place: Range<u32>,
        brackets: Node<'a>,
        guard: bool,
    ) -> Option<ValueType> {
        if self.types.has_packed_items(*receiver) {
            self.leave_to(chain, "M7");
            return None;
        }
        if let Rule::Later(module) = self.index_rule(receiver) {
            self.leave_to(chain, module);
            return None;
        }
        if self.type_view(receiver).wrapper.is_some() {
            self.report_list_operands(index_values(brackets));
            let cause = self.index_error(
                place,
                format!(
                    "Cannot index a value of type {}",
                    self.types.display(receiver)
                ),
            );
            self.mark_failed(chain, cause);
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
                let place = error.place.unwrap_or(place);
                let cause = match error.message {
                    IndexMessage::Plain(message) => self.index_error(place, message),
                    IndexMessage::WrongIndex(key, actual) => {
                        self.failure_message(place.clone(), [actual], move |body, [actual]| {
                            let expected = key.map_or_else(
                                || "an integer index".to_owned(),
                                |key| format!("a key of type {}", body.types.display(&key)),
                            );
                            body.index_error(
                                place,
                                format!(
                                    "Expected {expected}, found {}",
                                    body.types.display(&actual)
                                ),
                            );
                        })
                    }
                };
                self.mark_failed(chain, cause);
                None
            }
        }
    }

    fn index_result(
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
            return if self.refuses_every_index(receiver) {
                self.report_list_operands(index_values(brackets));
                Err(IndexError {
                    place: None,
                    message: IndexMessage::Plain(format!(
                        "Cannot index a value of type {}",
                        self.types.display(receiver)
                    )),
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
            if as_range(index).is_some() {
                return Err(IndexError::at(
                    index,
                    format!(
                        "Expected a key of type {}, not a slice",
                        self.types.display(&key)
                    ),
                ));
            }
            let Some(actual) = self.known_or_list_shape(index) else {
                return Ok(Some(element));
            };
            if !self.types.same(actual, key) {
                if self.open_list_shape(index).is_some() && self.types.parts_can_match(actual, key)
                {
                    return Ok(None);
                }
                self.report_list_operands([index]);
                return Err(IndexError::wrong_index(
                    index,
                    Some(key),
                    self.message_type(index, actual),
                ));
            }
            return Ok(Some(element));
        }
        if tuple {
            if as_range(index).is_some() {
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
                .and_then(|offset| self.types.tuple_item(receiver, offset, value.negative))
                .map(|(_, item)| item);
            return element.map(Some).ok_or_else(|| {
                IndexError::at(
                    index,
                    format!("Index is outside {}", self.types.display(receiver)),
                )
            });
        }
        let element = sequence.expect("sequence, tuple or dictionary");
        if let Some(range) = as_range(index) {
            match self.check_range_inputs(range) {
                Ok(()) => Ok(Some(sequence_index_type(self.types, element, index))),
                Err(stop) => {
                    self.states.set(index, TypeState::checked(Err(stop)));
                    Ok(None)
                }
            }
        } else {
            self.integer_index(index)?;
            Ok(Some(sequence_index_type(self.types, element, index)))
        }
    }

    fn integer_index(&mut self, node: Node<'a>) -> Result<bool, IndexError> {
        let Some(ty) = self.known_or_list_shape(node) else {
            return Ok(false);
        };
        if integer_type(&ty).is_some() {
            Ok(true)
        } else {
            self.report_list_operands([node]);
            Err(IndexError::wrong_index(
                node,
                None,
                self.message_type(node, ty),
            ))
        }
    }

    pub(super) fn iterable_element(&mut self, iterable: Node<'a>) -> CheckResult {
        let state = self.type_state(iterable);
        let ty = if let Some((_, shape)) = self.open_list_shape(iterable) {
            shape
        } else {
            state.clone().answer()?
        };
        if as_range(iterable).is_some() {
            return Ok(ty);
        }
        let rule = self.receiver_rule(&ty, |base| {
            iterable_item(self.types, base).is_some() || self.component_iterates(base)
        });
        match rule {
            Rule::Later(module) => {
                self.leave_to(iterable, module);
                Err(Stop::Later(module))
            }
            Rule::Local if self.component_iterates(&ty) => {
                self.leave_to(iterable, "M10");
                Err(Stop::Later("M10"))
            }
            Rule::Refused if self.not_iterable(&ty) || self.type_view(&ty).wrapper.is_some() => {
                self.report_list_operands([iterable]);
                let cause = self.failure_message(
                    iterable.range(),
                    [self.message_type(iterable, ty)],
                    move |body, [ty]| {
                        body.index_error(
                            iterable.range(),
                            format!("Cannot iterate a value of type {}", body.types.display(&ty)),
                        );
                    },
                );
                self.mark_failed(iterable, cause);
                Err(Stop::Failed(cause))
            }
            _ => {
                state.answer()?;
                iterable_item(self.types, &ty).ok_or(Stop::Missing)
            }
        }
    }

    pub(super) fn open_iterable_refused(&self, iterable: Node<'_>) -> bool {
        self.open_list_shape(iterable).is_some_and(|(_, shape)| {
            self.not_iterable(&shape)
                && iterable_item(self.types, &shape).is_none()
                && !self.component_iterates(&shape)
        })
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
            || self.types.with_name(ty, |name| {
                name == "StatsError" || self.types.is_nominal(name)
            }) == Some(true)
            || self.types.has_head(ty, "result")
            || self.is_tuple(ty)
    }

    pub(super) fn finish_range(&mut self, range: Node<'a>, iterated: bool) -> TypeState {
        let check = move |body: &mut Self| -> CheckResult {
            body.check_range_inputs(range)?;
            let counter = body.range_counter(range)?;
            if iterated {
                Ok(counter)
            } else {
                Err(Stop::Later("M11"))
            }
        };
        let inputs = self.open_inputs(range_values(range));
        if inputs.is_empty() || range_values(range).any(|part| self.open_list_shape(part).is_some())
        {
            TypeState::checked(check(self))
        } else {
            for value in range_values(range) {
                self.literals.hold(value);
            }
            TypeState::Open(self.defer(inputs, check))
        }
    }

    /// The integer and step rules apply to values, loops and slices alike.
    fn check_range_inputs(&mut self, range: Node<'a>) -> Result<(), Stop> {
        if has_syntax_error(range, self.syntax_errors) {
            return Err(Stop::Failed(crate::states::Failure::Syntax));
        }
        if let Some(cause) = self.failed_operand(range_values(range)) {
            return Err(Stop::Failed(cause));
        }
        if range_values(range).any(|part| self.never(part)) {
            return Err(Stop::Never);
        }
        if let TypeState::Later(module) = self.first_later(range_values(range)) {
            return Err(Stop::Later(module));
        }
        let mut waiting = None;
        for part in nodes(range) {
            let step = part.kind() == NodeKind::Step;
            let Some(value) = (if step { nodes(part).next() } else { Some(part) }) else {
                return Err(Stop::Missing);
            };
            if let TypeState::Open(input) = self.type_state(value)
                && self.open_list_shape(value).is_none()
            {
                waiting.get_or_insert(input);
                continue;
            }
            if !self.range_integer(value, step) {
                return Err(self.failure(value).map_or(Stop::Missing, Stop::Failed));
            }
            if step
                && matches!(self.known_value(value), Some(Known::Integer(n)) if n.magnitude == 0)
            {
                let cause = self.index_error(
                    value.range(),
                    "The step of a range must not be 0".to_owned(),
                );
                return Err(Stop::Failed(cause));
            }
        }
        waiting.map_or(Ok(()), |input| Err(Stop::Open(input)))
    }

    fn range_counter(&mut self, range: Node<'a>) -> CheckResult {
        let mut bounds = nodes(range).filter(|part| part.kind() != NodeKind::Step);
        let (lower, upper) = bounds.next().zip(bounds.next()).ok_or(Stop::Missing)?;
        let (a, b) = (
            self.type_state(lower).answer()?,
            self.type_state(upper).answer()?,
        );
        let counter = match (
            self.literals.untyped(lower).is_some(),
            self.literals.untyped(upper).is_some(),
        ) {
            (true, false) => self.literal_context(lower, Some(&b)).then_some(b),
            (false, true) => self.literal_context(upper, Some(&a)).then_some(a),
            (true, true) => (self.literal_context(lower, None)
                && self.literal_context(upper, None))
            .then_some(a),
            (false, false) => {
                if let Some(ty) = common_type(&a, &b) {
                    return Ok(ty);
                }
                let operator = tokens(range)
                    .find(|token| matches!(token.text(), "to" | "to+"))
                    .ok_or(Stop::Missing)?;
                let cause = self.promotion_error("Adding", operator, Some(lower), upper, &a, &b);
                return Err(Stop::Failed(cause));
            }
        };
        counter.ok_or_else(|| {
            self.failed_operand([lower, upper].into_iter())
                .map_or(Stop::Missing, Stop::Failed)
        })
    }

    fn range_integer(&mut self, value: Node<'a>, step: bool) -> bool {
        let Some(ty) = self.known_or_list_shape(value) else {
            return false;
        };
        if integer_type(&ty).is_some() {
            return true;
        }
        self.report_list_operands([value]);
        let kind = if step {
            "an integer step"
        } else {
            "integer bounds"
        };
        self.value_error(value, [self.message_type(value, ty)], move |body, [ty]| {
            let mut error = Diagnostic::error(
                "M2018",
                format!("A range needs {kind}, found {}", body.types.display(&ty)),
            )
            .at(Span::new(body.source, value.range()));
            if float_max(builtin_name(&ty)).is_some() {
                error = error.with_help("Use linspace for floating values.");
            }
            error
        });
        false
    }

    pub(super) fn index_error(&mut self, place: Range<u32>, message: String) -> Failure {
        self.report_error(Diagnostic::error("M2018", message).at(Span::new(self.source, place)))
    }
}

fn iterable_item(types: &TypeNames<'_>, ty: &ValueType) -> Option<ValueType> {
    match *ty {
        ValueType::STR => Some(ValueType::CHAR),
        ValueType::BYTES => Some(ValueType::U8),
        _ => sequence_element(types, ty)
            .map(|item| types.without_write(item))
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
        return as_range(index).is_none().then_some(item);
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
    if as_range(index).is_some() {
        types.apply("slice", [element])
    } else {
        // The access word qualifies the slice, not the value at the index.
        types.without_write(element)
    }
}

pub(super) fn dictionary(types: &TypeNames<'_>, ty: &ValueType) -> Option<(ValueType, ValueType)> {
    types.dictionary_parts(ty)
}
