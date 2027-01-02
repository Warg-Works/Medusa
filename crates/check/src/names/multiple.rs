//! Evaluate assignment values before unpacking and writing targets left to right.

use super::{
    Body, callable_origins::CallableValue, context::Expected, deferred::MessageType, flow::BlockId,
    indexing::index_context, members::sequence_element, nodes, rules::Rule, words,
};
use crate::{
    inference::Pending,
    scalar::Known,
    states::{Failure, Stop, TypeState},
    types::{TypeNames, ValueType},
};
use report::{Diagnostic, Span};
use std::{collections::HashSet, ops::Range};
use syntax::{Element, Node, NodeKind};

/// A whole value keeps its direct-conversion syntax; an unpacked piece does not.
pub(super) enum Part<'a> {
    Direct(Node<'a>),
    Item(Node<'a>),
    Projected(TypeState),
}

/// Binding data from the already evaluated right-hand side.
pub(super) struct Value {
    pub(super) ty: Option<ValueType>,
    pub(super) pending: Option<Pending>,
    pub(super) known: Option<Known>,
    pub(super) callable: Option<CallableValue>,
    pub(super) converted: bool,
    pub(super) failure: Option<Failure>,
    pub(super) never: bool,
    pub(super) empty_list: bool,
    pub(super) site: Option<Range<u32>>,
    pub(super) later: Option<&'static str>,
}

impl<'a> Part<'a> {
    pub(super) fn value(self, body: &mut Body<'a, '_>, expected: Option<&ValueType>) -> Value {
        let direct = matches!(self, Self::Direct(_));
        match self {
            Self::Direct(node) | Self::Item(node) => {
                body.literal_context(node, expected);
                let conversion = direct.then(|| body.conversions.get(&node.id())).flatten();
                let failure = body.failure(node);
                let converted = conversion.is_some();
                let ty = if failure.is_some() {
                    conversion.copied()
                } else {
                    body.type_with_contract(node, expected).ok()
                };
                Value {
                    ty,
                    pending: match body.states.at(node) {
                        TypeState::Open(pending) => Some(pending),
                        _ => None,
                    },
                    known: body.known_value(node),
                    callable: body.callable_origins.at(node),
                    converted,
                    failure,
                    never: body.never(node),
                    empty_list: node.kind() == NodeKind::List && nodes(node).next().is_none(),
                    site: Some(node.range()),
                    later: match body.type_state(node) {
                        TypeState::Later(module) => Some(module),
                        _ => None,
                    },
                }
            }
            Self::Projected(state) => {
                let never = matches!(state, TypeState::Never);
                let (ty, pending, failure, later) = match state.resolve(&body.inference) {
                    TypeState::Known(ty) => (Some(ty), None, None, None),
                    TypeState::Open(input) => (None, Some(input), None, None),
                    TypeState::Failed(cause) => (None, None, Some(cause), None),
                    TypeState::Later(module) => (None, None, None, Some(module)),
                    _ => (None, None, None, None),
                };
                Value {
                    ty,
                    pending,
                    known: None,
                    callable: None,
                    converted: false,
                    failure,
                    never,
                    empty_list: false,
                    site: None,
                    later,
                }
            }
        }
    }
}

/// A pending write. Place targets are visited at the write, not at declaration.
struct Write<'a> {
    target: Node<'a>,
    part: Part<'a>,
}

/// The state of one destructuring or parallel assignment in the syntax walk.
pub(super) struct Multiple<'a> {
    targets: Vec<Node<'a>>,
    values: Vec<Node<'a>>,
    writes: Option<Vec<Write<'a>>>,
    place: Option<Write<'a>>,
    declared: HashSet<&'a str>,
}

impl<'a> Multiple<'a> {
    pub(super) fn read(node: Node<'a>) -> Option<Self> {
        let mut targets = Vec::new();
        let mut children = node.children();
        loop {
            match children.next()? {
                Element::Node(target) => targets.push(target),
                Element::Token(token) if token.text() == "=" => break,
                Element::Token(token) if token.text() != "," => return None,
                _ => {}
            }
        }
        let values: Vec<_> = children
            .filter_map(|part| match part {
                Element::Node(value) => Some(value),
                _ => None,
            })
            .collect();
        if targets.is_empty()
            || values.is_empty()
            || (targets.len() == 1 && values.len() == 1 && !grouped(targets[0]))
        {
            return None;
        }
        Some(Self {
            targets,
            values,
            writes: None,
            place: None,
            declared: HashSet::new(),
        })
    }

    pub(super) fn values_start(&self) -> u32 {
        self.values[0].range().start
    }

    pub(super) fn unpacked_value(&self) -> Option<usize> {
        let [value] = self.values.as_slice() else {
            return None;
        };
        (self.targets.len() > 1 || grouped(self.targets[0])).then_some(value.id())
    }

    pub(super) fn context(&self, body: &Body<'a, '_>, value: Node<'a>) -> Option<Expected> {
        if self.values.len() != self.targets.len() {
            return None;
        }
        let index = self
            .values
            .binary_search_by_key(&value.range().start, |value| value.range().start)
            .ok()?;
        place_type(body, self.targets[index]).map(Expected::literal)
    }

    pub(super) fn next_place(
        &mut self,
        body: &mut Body<'a, '_>,
        block: Option<BlockId>,
    ) -> Option<Node<'a>> {
        body.block = block.unwrap_or_else(|| body.graph.detached());
        if let Some(Write { target, part }) = self.place.take() {
            if let Some(place) = body.constant_place(target) {
                body.constant_write(place, false, None);
            } else if let Part::Direct(value) | Part::Item(value) = part {
                body.write_expression(target, value);
            } else {
                let expected = match body.type_state(target) {
                    TypeState::Known(ty) => Some(ty),
                    _ => None,
                };
                let value = part.value(body, expected.as_ref());
                self.write(body, target, value);
            }
        }
        if self.writes.is_none() {
            self.writes = Some(self.plan_writes(body));
        }
        while let Some(Write { target, part }) = self.writes.as_mut()?.pop() {
            if target.kind() == NodeKind::Name {
                let expected = place_type(body, target);
                let value = part.value(body, expected.as_ref());
                self.write(body, target, value);
            } else {
                self.place = Some(Write { target, part });
                return Some(target);
            }
        }
        None
    }

    fn write(&mut self, body: &mut Body<'a, '_>, target: Node<'a>, mut value: Value) {
        if value.site.is_none()
            && let (Some(actual), Some(expected)) = (value.ty.as_ref(), place_type(body, target))
        {
            value.ty = Some(body.fit_type(target, *actual, &expected, false));
        }
        let name = (target.kind() == NodeKind::Name)
            .then(|| words(target).next())
            .flatten();
        if let Some(name) = name
            && self.declared.contains(name.text())
        {
            if let Some(kind) = body.binding_kind(name) {
                body.declare(name, kind, value.ty);
            }
            return;
        }
        if let Some(place) = body.constant_place(target) {
            body.constant_write(place, target.kind() == NodeKind::Name, None);
            return;
        }
        if let Some(name) = name {
            if let Some(kind) = body.binding_kind(name) {
                if body.local(name.text()).is_none() {
                    self.declared.insert(name.text());
                }
                body.assign_value(name, kind, value);
            }
        } else if value.failure.is_none()
            && let Some(input) = value.pending
        {
            let mut inputs = body.open_inputs([target]);
            inputs.push(input);
            body.defer_effect(inputs, move |body| {
                let Some(actual) = body.inference.known(input) else {
                    return;
                };
                let TypeState::Known(expected) = body.type_state(target) else {
                    return;
                };
                let actual = body.fit_type(target, actual, &expected, false);
                body.write_place(target, Some(actual));
            });
        } else if value.failure.is_none() {
            body.write_place(target, value.ty);
        }
    }

    fn plan_writes(&self, body: &mut Body<'a, '_>) -> Vec<Write<'a>> {
        let mut pending = Vec::new();
        if self.values.len() == 1 && self.targets.len() > 1 {
            let value = self.values[0];
            let parts = unpack(body, Part::Item(value), &self.targets, value.range());
            pending.extend(self.targets.iter().copied().zip(parts).rev());
        } else {
            let count = self.targets.len().min(self.values.len());
            let extra = self.targets.get(count).or_else(|| self.values.get(count));
            let cause = extra.map(|extra| {
                body.unpack_error(
                    extra.range(),
                    "Different numbers of assignment targets and values",
                )
            });
            let parts = self
                .values
                .iter()
                .copied()
                .map(Part::Direct)
                .chain(cause.into_iter().flat_map(|cause| {
                    std::iter::repeat_with(move || Part::Projected(TypeState::Failed(cause)))
                }))
                .take(self.targets.len())
                .collect::<Vec<_>>();
            pending.extend(self.targets.iter().copied().zip(parts).rev());
        }
        let mut writes = Vec::new();
        while let Some((target, value)) = pending.pop() {
            match target.kind() {
                NodeKind::Paren | NodeKind::Argument => {
                    if let Some(inner) = nodes(target).last() {
                        pending.push((inner, value));
                    }
                }
                NodeKind::Tuple => {
                    let items: Vec<_> = nodes(target).collect();
                    let parts = unpack(body, value, &items, target.range());
                    pending.extend(items.into_iter().zip(parts).rev());
                }
                _ => {
                    if let Some(fields) = record_fields(target) {
                        let start = pending.len();
                        pending.extend(
                            nodes(fields)
                                .map(|field| (field, Part::Projected(TypeState::Later("M6")))),
                        );
                        pending[start..].reverse();
                    } else {
                        writes.push(Write {
                            target,
                            part: value,
                        });
                    }
                }
            }
        }
        writes.reverse();
        writes
    }
}

fn grouped(target: Node<'_>) -> bool {
    matches!(target.kind(), NodeKind::Tuple | NodeKind::Paren) || record_fields(target).is_some()
}

fn record_fields(target: Node<'_>) -> Option<Node<'_>> {
    (target.kind() == NodeKind::Chain)
        .then(|| nodes(target).last())
        .flatten()
        .filter(|postfix| postfix.kind() == NodeKind::Arguments)
}

fn unpack<'a>(
    body: &mut Body<'a, '_>,
    part: Part<'a>,
    targets: &[Node<'a>],
    place: Range<u32>,
) -> Vec<Part<'a>> {
    let count = targets.len();
    let (state, place) = match part {
        Part::Direct(node) | Part::Item(node) if node.kind() == NodeKind::Tuple => {
            let mut values: Vec<_> = nodes(node).collect();
            let cause = if values.len() != count {
                body.report_list_operands(values.iter().copied());
                let extra = values
                    .get(count)
                    .or_else(|| targets.get(values.len()))
                    .map_or(place, |value| value.range());
                Some(body.unpack_error(extra, "The number of tuple items must match its targets"))
            } else {
                None
            };
            values.truncate(count);
            return values
                .into_iter()
                .map(Part::Item)
                .chain(cause.into_iter().flat_map(|cause| {
                    std::iter::repeat_with(move || Part::Projected(TypeState::Failed(cause)))
                }))
                .take(count)
                .collect();
        }
        Part::Direct(node) | Part::Item(node) => {
            let state = body.type_state(node);
            if let TypeState::Known(ty) = &state
                && let Rule::Later(module) = body.destructure_rule(ty)
            {
                body.leave_to(node, module);
                return (0..count)
                    .map(|_| Part::Projected(TypeState::Later(module)))
                    .collect();
            }
            (state, node.range())
        }
        Part::Projected(state) => (state, place),
    };
    body.project_parts(state, count, place)
        .into_iter()
        .map(Part::Projected)
        .collect()
}

fn place_type(body: &Body<'_, '_>, target: Node<'_>) -> Option<ValueType> {
    match target.kind() {
        NodeKind::Name => {
            let binding = body.local(target.text())?;
            match binding.state.resolve(&body.inference) {
                TypeState::Known(ty) => Some(ty),
                _ => None,
            }
        }
        NodeKind::Chain => {
            let mut parts = nodes(target);
            let mut ty = place_type(body, parts.next()?)?;
            for part in parts {
                ty = match part.kind() {
                    NodeKind::Brackets => index_context(body.types, &ty, part)?,
                    NodeKind::Member => body.place_field_type(&ty, words(part).next()?.text())?,
                    _ => return None,
                };
            }
            Some(ty)
        }
        _ => None,
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn unpack_error(&mut self, place: Range<u32>, message: &str) -> Failure {
        self.report_error(Diagnostic::error("M2034", message).at(Span::new(self.source, place)))
    }

    fn destructure_rule(&self, ty: &ValueType) -> Rule {
        self.receiver_rule(ty, |base| {
            self.types.is_interned_tuple(base)
                || destructurable_sequence(self.types, base).is_some()
        })
    }

    fn destructure_tuple(&self, ty: &ValueType) -> Option<Vec<ValueType>> {
        self.types.tuple_parts(ty)
    }

    pub(super) fn project_parts(
        &mut self,
        state: TypeState,
        count: usize,
        place: Range<u32>,
    ) -> Vec<TypeState> {
        match state.resolve(&self.inference) {
            TypeState::Known(ty) => {
                match self.destructure_types(MessageType::at(ty, None), count, place) {
                    Ok(types) => types.into_iter().map(TypeState::Known).collect(),
                    Err(stop) => vec![TypeState::checked(Err(stop)); count],
                }
            }
            TypeState::Open(input) => {
                if let Some(crate::inference::Shape::Tuple(parts)) = self.inference.shape(input) {
                    if parts.len() == count {
                        return parts.clone();
                    }
                    self.inference.report_type_error(input);
                    let cause = self
                        .unpack_error(place, "The number of tuple items must match its targets");
                    return vec![TypeState::Failed(cause); count];
                }
                if let Some(ty) = self.inference.partial_type(input)
                    && self.destructure_rule(&ty) == Rule::Refused
                {
                    self.inference.report_type_error(input);
                    let stop = self
                        .destructure_types(MessageType::at(ty, Some(input)), count, place)
                        .expect_err("refused destructuring");
                    return vec![TypeState::checked(Err(stop)); count];
                }
                self.defer_parts(input, count, move |body| {
                    let ty = body.inference.known(input).ok_or(Stop::Missing)?;
                    body.destructure_types(MessageType::at(ty, None), count, place)
                })
                .into_iter()
                .map(TypeState::Open)
                .collect()
            }
            other => vec![other; count],
        }
    }

    fn destructure_types(
        &mut self,
        message_type: MessageType,
        count: usize,
        place: Range<u32>,
    ) -> Result<Vec<ValueType>, Stop> {
        let ty = &message_type.fallback;
        if self.types.has_packed_items(*ty) {
            return Err(Stop::Later("M7"));
        }
        if let Rule::Later(module) = self.destructure_rule(ty) {
            return Err(Stop::Later(module));
        }
        if let Some(types) = self.destructure_tuple(ty) {
            if types.len() != count {
                return Err(Stop::Failed(self.unpack_error(
                    place,
                    "The number of tuple items must match its targets",
                )));
            }
            Ok(types)
        } else if let Some(element) = destructurable_sequence(self.types, ty) {
            Ok(vec![element; count])
        } else {
            let cause = self.failure_message(place.clone(), [message_type], move |body, [ty]| {
                body.unpack_error(
                    place,
                    &format!(
                        "Cannot take apart a value of type {}",
                        body.types.display(&ty)
                    ),
                );
            });
            Err(Stop::Failed(cause))
        }
    }
}

fn destructurable_sequence(types: &TypeNames<'_>, ty: &ValueType) -> Option<ValueType> {
    (!types.has_head(ty, "buffer"))
        .then(|| sequence_element(types, ty))
        .flatten()
}
