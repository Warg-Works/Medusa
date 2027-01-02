//! Type collection literals and compare their items to peer or declared types.

use super::{
    Body,
    arithmetic::numeric,
    context::{Direct, Expected, ExpectedFrom},
    deferred::MessageType,
    indexing::dictionary,
    nodes,
};
use crate::{
    inference::{OpenItems, Pending, Shape},
    states::{Failure, Stop, TypeState},
    types::{TypeNames, ValueType, builtin_name, integer_layout as integer_type, scalar_type},
};
use report::{Diagnostic, Span};
use std::{collections::HashSet, ops::Range};
use syntax::{Node, NodeKind};

/// A clash known from the list's nesting; later evidence can improve its wording.
struct ItemClash<'a> {
    item: Node<'a>,
    origin: Option<Range<u32>>,
    wanted: ValueType,
    found: ValueType,
    open: Pending,
    open_is_item: bool,
}

/// A candidate's expected types in the literal's source order.
enum CollectionContract {
    Element(ValueType),
    Pair(ValueType, ValueType),
    Tuple(Vec<ValueType>),
}

impl CollectionContract {
    fn item(&self, index: usize) -> ValueType {
        match self {
            Self::Element(item) => *item,
            Self::Pair(key, value) => {
                if index.is_multiple_of(2) {
                    *key
                } else {
                    *value
                }
            }
            Self::Tuple(items) => items[index],
        }
    }
}

pub(super) fn bracket_element(
    types: &TypeNames<'_>,
    kind: NodeKind,
    ty: &ValueType,
) -> Option<ValueType> {
    match kind {
        NodeKind::List => types
            .list_element(ty)
            .or_else(|| types.applied_part(ty, "array", 0)),
        NodeKind::Set => types.applied_part(ty, "set", 0),
        _ => None,
    }
}

pub(super) fn generated_item(types: &TypeNames<'_>, ty: &ValueType) -> Option<ValueType> {
    types.applied_part(ty, "generator", 0)
}

pub(super) fn dictionary_generator(pair: Node<'_>) -> Option<Node<'_>> {
    (pair.kind() == NodeKind::Pair)
        .then(|| nodes(pair).nth(1))
        .flatten()
        .filter(|value| value.kind() == NodeKind::Generator)
}

/// The part that determines the collection type and its enclosing syntax.
#[derive(Clone, Copy)]
pub(super) struct Comprehension<'a> {
    pub(super) key: Option<Node<'a>>,
    result: Node<'a>,
}

impl<'a> Comprehension<'a> {
    pub(super) fn new(
        generator: Node<'a>,
        parent: Option<Node<'a>>,
        grandparent: Option<Node<'a>>,
    ) -> Self {
        let key = parent
            .filter(|node| node.kind() == NodeKind::Pair)
            .and_then(|pair| nodes(pair).next());
        let result = if key.is_some() {
            grandparent.filter(|node| node.kind() == NodeKind::Dict)
        } else {
            parent.filter(|node| {
                matches!(
                    node.kind(),
                    NodeKind::List | NodeKind::Set | NodeKind::Paren
                )
            })
        };
        Self {
            key,
            result: result.unwrap_or(generator),
        }
    }
}

/// A single unfiltered clause whose binding is also the whole item.
pub(super) fn passthrough_source(generator: Node<'_>) -> Option<Node<'_>> {
    let mut parts = nodes(generator);
    let item = parts.next()?;
    let clause = parts
        .next()
        .filter(|node| node.kind() == NodeKind::Clause)?;
    let mut inputs = nodes(clause);
    let binder = inputs.next()?;
    let source = inputs.next()?;
    (parts.next().is_none()
        && inputs.next().is_none()
        && item.kind() == NodeKind::Name
        && binder.kind() == NodeKind::Name
        && item.text() == binder.text())
    .then_some(source)
}

pub(super) fn dictionary_operands(literal: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    nodes(literal).flat_map(|pair| {
        let mut items = nodes(pair);
        if let Some(generator) = dictionary_generator(pair) {
            [Some(generator), None]
        } else {
            [items.next(), items.next()]
        }
        .into_iter()
        .flatten()
    })
}

impl<'a> Body<'a, '_> {
    /// An invalid operation does not require types for the anonymous literals it consumes.
    pub(super) fn abandon_failed_literal_inputs(&mut self, node: Node<'a>) {
        use NodeKind::*;
        let Some(cause) = self.failure(node) else {
            return;
        };
        let mut work: Vec<_> = match node.kind() {
            Dict => dictionary_operands(node).collect(),
            Match => super::conditions::match_values(node).collect(),
            Paren | Prefix | Binary | Comparison | Chain | Arguments | Argument | Brackets
            | List | Set | Tuple | Conditional => nodes(node).collect(),
            _ => return,
        };
        while let Some(value) = work.pop() {
            if let TypeState::Open(input) = self.type_state(value) {
                self.inference.abandon_anonymous_list(input, cause);
            } else if matches!(value.kind(), Arguments | Argument | Brackets) {
                work.extend(nodes(value));
            }
        }
    }

    /// A broken annotation cannot supply a type for its initializer.
    pub(super) fn abandon_damaged_initializer(&mut self, node: Node<'a>) {
        let Some((annotation, value)) = super::annotated_value(node) else {
            return;
        };
        let cause = self.failure(annotation).or_else(|| {
            let equal = super::tokens(node).find(|token| token.text() == "=")?;
            crate::syntax_error_in(
                annotation.range().start..equal.range().end,
                self.syntax_errors,
            )
            .then_some(Failure::Syntax)
        });
        if let Some(cause) = cause
            && let TypeState::Open(input) = self.type_state(value)
        {
            self.inference.abandon_anonymous_list(input, cause);
        }
    }

    /// Join the item types of independently evaluated list values.
    pub(super) fn join_open_lists(&mut self, values: &[Node<'a>]) -> Option<Pending> {
        let (&first, rest) = values.split_first()?;
        let pending = values
            .iter()
            .map(|&value| match self.type_state(value) {
                TypeState::Open(input) if self.inference.is_open_list(input) => Some(input),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let input = *pending.first()?;
        rest.iter()
            .all(|&other| {
                self.agree_value_parts(
                    self.type_state(first),
                    self.type_state(other),
                    other.range(),
                )
            })
            .then_some(input)
    }

    /// Choices share the element types of corresponding parts, not their bindings.
    pub(super) fn join_value_parts(&mut self, values: &[Node<'a>]) -> Option<Shape> {
        let (&first, rest) = values.split_first()?;
        let state = self.type_state(first);
        for &node in rest {
            if !self.agree_value_parts(state.clone(), self.type_state(node), node.range()) {
                return None;
            }
        }
        values
            .iter()
            .find_map(|&value| match self.states.at(value) {
                TypeState::Open(input) => self.inference.shape(input).cloned(),
                _ => None,
            })
    }

    pub(super) fn agree_value_parts(
        &mut self,
        first: TypeState,
        other: TypeState,
        place: Range<u32>,
    ) -> bool {
        let mut work = vec![(first, other)];
        let mut related = HashSet::new();
        let mut links = Vec::new();
        let mut contracts = Vec::new();
        let mut waiting = Vec::new();
        while let Some((first, other)) = work.pop() {
            match (
                first.resolve(&self.inference),
                other.resolve(&self.inference),
            ) {
                (TypeState::Open(a), TypeState::Open(b)) => {
                    if self.inference.same_type(a, b) || !related.insert((a, b)) {
                        continue;
                    }
                    if self.inference.is_open_list(a) && self.inference.is_open_list(b) {
                        if let (Some(a), Some(b)) = (
                            self.inference.stored_element(a),
                            self.inference.stored_element(b),
                        ) {
                            work.push((TypeState::Open(a), TypeState::Open(b)));
                        }
                        links.push((a, b));
                        continue;
                    }
                    match (self.inference.shape(a), self.inference.shape(b)) {
                        (None, Some(Shape::Items("list", _, true)))
                            if self.inference.is_open_list(a) =>
                        {
                            waiting.push((a, b));
                        }
                        (Some(Shape::Items("list", _, true)), None)
                            if self.inference.is_open_list(b) =>
                        {
                            waiting.push((b, a));
                        }
                        (Some(Shape::Tuple(a)), Some(Shape::Tuple(b))) if a.len() == b.len() => {
                            work.extend(a.iter().cloned().zip(b.iter().cloned()));
                        }
                        (Some(Shape::Dict(ka, a, true)), Some(Shape::Dict(kb, b, true)))
                            if self.types.same(*ka, *kb) =>
                        {
                            work.push((a.clone(), b.clone()));
                        }
                        (Some(Shape::Items(ha, a, true)), Some(Shape::Items(hb, b, true)))
                            if ha == hb =>
                        {
                            work.push((a[0].clone(), b[0].clone()));
                        }
                        _ => return false,
                    }
                }
                (TypeState::Open(input), TypeState::Known(ty))
                | (TypeState::Known(ty), TypeState::Open(input)) => {
                    if self.open_list_clash(input, &ty).is_none()
                        && (self.inference.has_form(input)
                            || self.inference.element_owner(input).is_some())
                    {
                        contracts.push((input, ty));
                    } else {
                        return false;
                    }
                }
                (TypeState::Known(a), TypeState::Known(b)) if self.types.same(a, b) => {}
                _ => return false,
            }
        }
        if !links
            .into_iter()
            .all(|(a, b)| self.inference.unify_lists(a, b))
        {
            return false;
        }
        for (input, ty) in contracts {
            self.apply_open_context(input, &ty, place.clone(), ExpectedFrom::Peer);
        }
        for (receiver, argument) in waiting {
            self.inference
                .wait_for_evidence(receiver, argument, place.clone());
        }
        true
    }

    pub(super) fn constrain_dictionary_values(
        &mut self,
        values: &[Node<'a>],
        expected: Option<&Expected>,
    ) {
        let items = || values.iter().copied().skip(1).step_by(2);
        let context = expected
            .and_then(|expected| {
                dictionary(self.types, &expected.ty)
                    .map(|(_, value)| (value, expected.origin.clone(), ExpectedFrom::Place))
            })
            .or_else(|| {
                items().find_map(|item| match self.type_state(item) {
                    TypeState::Known(ty) => Some((ty, Some(item.range()), ExpectedFrom::Peer)),
                    _ => None,
                })
            });
        if let Some((ty, origin, from)) = context {
            for item in items() {
                self.apply_value_evidence(item, &ty, origin.clone(), from);
            }
        } else {
            self.join_value_parts(&items().collect::<Vec<_>>());
        }
    }

    pub(super) fn open_collection_shape(
        &self,
        literal: Node<'_>,
        values: &[Node<'a>],
    ) -> Option<Shape> {
        if !values
            .iter()
            .any(|&value| matches!(self.type_state(value), TypeState::Open(_)))
        {
            return None;
        }
        match literal.kind() {
            NodeKind::Tuple => Some(Shape::Tuple(
                values.iter().map(|&node| self.type_state(node)).collect(),
            )),
            NodeKind::List | NodeKind::Set => {
                let head = if literal.kind() == NodeKind::List {
                    "list"
                } else {
                    "set"
                };
                let mut parts: Vec<_> = values.iter().map(|&node| self.type_state(node)).collect();
                if let [only] = values
                    && only.kind() == NodeKind::Generator
                    && let TypeState::Open(output) = parts[0]
                {
                    let Some(Shape::Generator(item)) = self.inference.shape(output) else {
                        return None;
                    };
                    parts[0] = item.clone();
                }
                let agreed = matches!(parts.as_slice(), [_])
                    || matches!(parts.first(), Some(TypeState::Open(first)) if parts[1..]
                        .iter().all(|item| matches!(item, TypeState::Open(other)
                            if self.inference.same_type(*first, *other))));
                Some(Shape::Items(head, parts, agreed))
            }
            NodeKind::Dict => {
                let first = nodes(literal).next()?;
                let (key, value) = if let Some(generator) = dictionary_generator(first) {
                    (nodes(first).next()?, nodes(generator).next()?)
                } else {
                    (*values.first()?, *values.get(1)?)
                };
                let TypeState::Known(key) = self.type_state(key) else {
                    return None;
                };
                let value = self.type_state(value);
                let agreed = values.len() <= 2
                    || values.as_chunks::<2>().0.iter().all(|&[k, v]| {
                        matches!(self.type_state(k), TypeState::Known(ty) if self.types.same(ty, key))
                            && matches!((&value, self.type_state(v)),
                                (TypeState::Open(a), TypeState::Open(b)) if self.inference.same_type(*a, b))
                    });
                Some(Shape::Dict(key, value, agreed))
            }
            _ => None,
        }
    }

    /// Pass an enclosing option, refinement or union's item contracts to a literal.
    pub(super) fn collection_context(
        &self,
        node: Node<'_>,
        expected: &Expected,
    ) -> Option<Expected> {
        if !expected.constrains_list()
            || !matches!(
                node.kind(),
                NodeKind::List | NodeKind::Set | NodeKind::Tuple | NodeKind::Dict
            )
        {
            return None;
        }
        let targets = self.collection_targets(node, expected);
        let mut candidates = targets.into_iter();
        let first = candidates.next()?;
        candidates
            .next()
            .is_none()
            .then(|| expected.for_type(first))
    }

    fn collection_targets(&self, node: Node<'_>, expected: &Expected) -> Vec<ValueType> {
        if !expected.constrains_list()
            || !matches!(
                node.kind(),
                NodeKind::List | NodeKind::Set | NodeKind::Tuple | NodeKind::Dict
            )
        {
            return Vec::new();
        }
        self.types
            .literal_targets(&expected.ty)
            .into_iter()
            .filter(|ty| {
                !self.types.same(*ty, expected.ty)
                    && has_collection_shape(self.types, node.kind(), ty)
            })
            .collect()
    }

    pub(super) fn union_collection(
        &mut self,
        node: Node<'a>,
        values: &[Node<'a>],
        expected: &Expected,
    ) -> Option<Option<ValueType>> {
        let targets = self.collection_targets(node, expected);
        if targets.len() < 2
            || values.is_empty()
            || values
                .iter()
                .any(|value| value.kind() == NodeKind::Generator)
        {
            return None;
        }
        let inputs = self.open_inputs(values.iter().copied());
        if inputs.is_empty() {
            return Some(self.choose_collection_type(node, values, targets, expected));
        }
        for &value in values {
            self.literals.hold(value);
        }
        let expected = expected.clone();
        let values = values.to_vec();
        let output = self.defer(inputs, move |body| {
            body.run_value_check(node, |body| {
                body.choose_collection_type(node, &values, targets, &expected)
            })
        });
        self.remember_pending(node, output);
        Some(None)
    }

    fn choose_collection_type(
        &mut self,
        node: Node<'a>,
        values: &[Node<'a>],
        targets: Vec<ValueType>,
        expected: &Expected,
    ) -> Option<ValueType> {
        use super::rules::Rule;
        let mut viable: Vec<_> = targets
            .iter()
            .filter_map(|&ty| {
                let contract = match node.kind() {
                    NodeKind::Tuple => CollectionContract::Tuple(
                        self.types
                            .tuple_parts(&ty)
                            .filter(|parts| parts.len() == values.len())?,
                    ),
                    NodeKind::Dict => {
                        let (key, value) = dictionary(self.types, &ty)?;
                        CollectionContract::Pair(key, value)
                    }
                    _ => {
                        if self
                            .types
                            .applied_part(&ty, "array", 1)
                            .and_then(|count| self.types.integer_argument(count))
                            .is_some_and(|count| count != values.len() as u128)
                        {
                            return None;
                        }
                        CollectionContract::Element(bracket_element(self.types, node.kind(), &ty)?)
                    }
                };
                Some((ty, contract))
            })
            .collect();
        if viable.is_empty() {
            return self.collection_literal(node, Some(&expected.for_type(*targets.first()?)));
        }
        for (index, &item) in values.iter().enumerate() {
            let TypeState::Known(actual) = self.type_state(item) else {
                return None;
            };
            viable.retain(|(_, contract)| {
                let ty = contract.item(index);
                self.literals.untyped(item).is_some_and(|number| {
                    self.types
                        .literal_targets(&ty)
                        .iter()
                        .any(|target| number.fits(builtin_name(target)) == Some(true))
                }) || (self.character_literal(item).is_some()
                    && self.types.literal_targets(&ty).contains(&ValueType::CHAR))
                    || self.place_rule(&actual, &ty, false) != Rule::Refused
            });
            if viable.is_empty() {
                let diagnostic = Diagnostic::error(
                    "M2008",
                    format!(
                        "Element has type {}; no member of {} fits the literal",
                        self.types.display(&actual),
                        self.types.display(&expected.ty)
                    ),
                );
                let origin = expected.origin.clone();
                self.value_error(node, [], move |body, []| {
                    body.at_item(item.range(), diagnostic, origin)
                });
                return None;
            }
        }
        let ty = viable[0].0;
        let expected = expected.for_type(ty);
        if node.kind() == NodeKind::Dict {
            self.dictionary_literal(node, Some(&expected))
        } else {
            self.collection_literal(node, Some(&expected))
        }
    }

    /// An unknown element type does not hide a clash in the number of list layers.
    pub(super) fn list_shape_conflict(
        &mut self,
        literal: Node<'a>,
        expected: Option<&Expected>,
        items: &[Node<'a>],
    ) -> bool {
        let expected =
            expected.filter(|expected| !matches!(expected.direct, Direct::Compound { .. }));
        let (start, step, supplied) = match literal.kind() {
            NodeKind::List | NodeKind::Set => (
                0,
                1,
                expected
                    .and_then(|expected| bracket_element(self.types, literal.kind(), &expected.ty)),
            ),
            NodeKind::Dict => (
                1,
                2,
                expected.and_then(|expected| {
                    dictionary(self.types, &expected.ty).map(|(_, value)| value)
                }),
            ),
            _ => return false,
        };
        if items
            .iter()
            .any(|&item| self.has_failure(item) || self.never(item))
        {
            return false;
        }
        let mut items = items.iter().copied().skip(start).step_by(step);
        let Some(first) = items.next() else {
            return false;
        };
        let first_type = self.type_state(first);
        let conflict = if let Some(ty) = supplied {
            std::iter::once(first).chain(items).find_map(|item| {
                let TypeState::Open(open) = self.type_state(item) else {
                    return None;
                };
                Some(ItemClash {
                    item,
                    origin: expected.and_then(|expected| expected.origin.clone()),
                    wanted: ty,
                    found: self.open_list_clash(open, &ty)?,
                    open,
                    open_is_item: true,
                })
            })
        } else {
            items.find_map(|item| {
                let (wanted, found, open, open_is_item) = match (&first_type, self.type_state(item))
                {
                    (TypeState::Open(open), TypeState::Known(ty)) => {
                        (self.open_list_clash(*open, &ty)?, ty, *open, false)
                    }
                    (TypeState::Known(ty), TypeState::Open(open)) => {
                        (*ty, self.open_list_clash(open, ty)?, open, true)
                    }
                    _ => return None,
                };
                Some(ItemClash {
                    item,
                    origin: Some(first.range()),
                    wanted,
                    found,
                    open,
                    open_is_item,
                })
            })
        };
        if let Some(conflict) = conflict {
            self.inference.report_type_error(conflict.open);
            let message_types = [
                MessageType::at(
                    conflict.wanted,
                    (!conflict.open_is_item).then_some(conflict.open),
                ),
                MessageType::at(
                    conflict.found,
                    conflict.open_is_item.then_some(conflict.open),
                ),
            ];
            self.value_error(literal, message_types, move |body, [wanted, found]| {
                body.item_diagnostic(conflict.item.range(), wanted, found, conflict.origin)
            });
            true
        } else {
            false
        }
    }

    pub(super) fn open_list_literal(
        &mut self,
        literal: Node<'a>,
        expected: Option<&Expected>,
        items: &[Node<'a>],
    ) -> bool {
        // No element type can make an empty list fit a scalar contract.
        if literal.kind() != NodeKind::List
            || expected.is_some_and(|expected| {
                self.types.applied_part(&expected.ty, "array", 1).is_some()
                    || (items.is_empty()
                        && expected.constrains_list()
                        && scalar_type(builtin_name(&expected.ty)))
            })
            || !items.iter().all(|&item| {
                item.kind() != NodeKind::Generator
                    && matches!(self.type_state(item), TypeState::Open(input)
                        if self.inference.has_form(input))
            })
        {
            return false;
        }
        // The items have one type but are still separate values.
        self.join_value_parts(items);
        let list = self.inference.list_literal(literal);
        self.remember_pending(literal, list);
        for &item in items {
            self.element_evidence(list, item);
        }
        true
    }

    pub(super) fn finish_generator(
        &mut self,
        node: Node<'a>,
        comprehension: Comprehension<'a>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let value = nodes(node).next()?;
        let key = comprehension.key;
        let items = key.into_iter().chain([value]);
        if nodes(node)
            .nth(1)
            .and_then(|clause| nodes(clause).nth(1))
            .is_some_and(|iterable| self.never(iterable))
        {
            self.states.set(node, TypeState::Never);
            return None;
        }
        if let Some(cause) = self.failed_operand(items.clone().chain(nodes(node).skip(1))) {
            for item in items {
                if let TypeState::Open(input) = self.type_state(item) {
                    self.inference.abandon_anonymous_list(input, cause);
                }
            }
            self.states.set(node, TypeState::Failed(cause));
            return None;
        }
        if let TypeState::Later(module) = self.first_later(items.clone().chain(nodes(node).skip(1)))
        {
            self.leave_to(node, module);
            return None;
        }
        if items.clone().any(|item| self.never(item)) {
            self.open_comprehension(node, comprehension, value, expected);
            return None;
        }
        let expected = expected.cloned();
        let result = move |body: &mut Self| {
            let item = if let Some(key) = key {
                let contract = expected
                    .as_ref()
                    .and_then(|expected| dictionary(body.types, &expected.ty));
                let origin = expected
                    .as_ref()
                    .and_then(|expected| expected.origin.clone());
                let key_type = body.dictionary_item(
                    node,
                    [key],
                    contract.as_ref().map(|(key, _)| key),
                    origin.clone(),
                )?;
                let value_type = body.dictionary_item(
                    node,
                    [value],
                    contract.as_ref().map(|(_, value)| value),
                    origin,
                )?;
                body.types.apply("tuple", [key_type, value_type])
            } else {
                let TypeState::Known(ty) = body.type_state(value) else {
                    return None;
                };
                ty
            };
            Some(body.types.apply("generator", [item]))
        };
        let deferred = result.clone();
        if self.defer_value(node, items, move |body| {
            body.run_value_check(node, deferred)
        }) {
            if key.is_none()
                && let TypeState::Open(output) = self.states.at(node)
            {
                self.inference
                    .remember_shape(output, Shape::Generator(self.type_state(value)));
            }
            None
        } else {
            result(self)
        }
    }

    fn open_comprehension(
        &mut self,
        node: Node<'a>,
        comprehension: Comprehension<'a>,
        value: Node<'a>,
        expected: Option<&Expected>,
    ) {
        let result = comprehension.result;
        let input = match result.kind() {
            NodeKind::List => self.inference.list_literal(result),
            NodeKind::Set => self.inference.open_collection(OpenItems::Set, result),
            NodeKind::Dict => {
                let Some(key) = comprehension.key else { return };
                let contract = expected.and_then(|expected| dictionary(self.types, &expected.ty));
                let origin = expected.and_then(|expected| expected.origin.clone());
                let mut parts = [None; 2];
                let mut waiting = None;
                for (side, part) in [key, value].into_iter().enumerate() {
                    match self.type_state(part) {
                        TypeState::Never => {}
                        TypeState::Open(input) => waiting = Some((side, part, input)),
                        _ => {
                            let want = contract.as_ref().map(|(key, value)| [key, value][side]);
                            let Some(ty) =
                                self.dictionary_item(result, [part], want, origin.clone())
                            else {
                                self.states.set(node, self.states.at(result));
                                return;
                            };
                            parts[side] = Some(ty);
                        }
                    }
                }
                let [key, value] = parts;
                let input = self
                    .inference
                    .open_collection(OpenItems::Dictionary(key, value), result);
                if let Some((side, part, waiting)) = waiting {
                    self.inference.wait_for_dictionary_part(input);
                    self.after_checks([waiting], move |body| {
                        let answer = body.type_state(part).answer().and_then(|_| {
                            let want = body
                                .inference
                                .dictionary_contract(input)
                                .map(|(key, value)| [key, value][side]);
                            body.run_value_check(result, |body| {
                                body.dictionary_item(result, [part], want.as_ref(), origin)
                            })
                        });
                        body.inference.settle_dictionary_part(
                            input,
                            side == 0,
                            answer,
                            part.range(),
                        );
                        Err(Stop::NoValue)
                    });
                }
                input
            }
            _ => {
                let input = self.inference.open_collection(OpenItems::Generator, result);
                self.remember_pending(node, input);
                return;
            }
        };
        self.remember_pending(result, input);
        let generator = self.defer([input], move |body| {
            let ty = body.inference.known(input).ok_or(Stop::Missing)?;
            let item = if let Some((key, value)) = dictionary(body.types, &ty) {
                body.types.apply("tuple", [key, value])
            } else {
                bracket_element(body.types, result.kind(), &ty).ok_or(Stop::Missing)?
            };
            Ok(body.types.apply("generator", [item]))
        });
        self.remember_pending(node, generator);
    }

    pub(super) fn dictionary_literal(
        &mut self,
        literal: Node<'a>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let mut pairs = nodes(literal).peekable();
        let Some(first) = pairs.peek().copied() else {
            if let Some(expected) =
                expected.filter(|expected| !matches!(expected.direct, Direct::Compound { .. }))
            {
                let ty = expected.ty;
                if dictionary(self.types, &ty).is_some() {
                    if !self.types.has_open_part(ty) {
                        return Some(ty);
                    }
                } else {
                    // Parentheses preserve the contract even when they pass it as an operand.
                    match self
                        .collection_targets(literal, &Expected::literal(ty))
                        .as_slice()
                    {
                        &[target] if !self.types.has_open_part(target) => return Some(target),
                        [] => {
                            // The shape suffices for a mismatch without guessing either part.
                            let hole = self.types.open_part();
                            let shape = self.types.dictionary(hole, hole);
                            if self.place_rule(&shape, &ty, false) == super::rules::Rule::Refused {
                                return Some(shape);
                            }
                        }
                        _ => {}
                    }
                }
            }
            self.leave_to(literal, "M11");
            return None;
        };
        if let Some(generator) = dictionary_generator(first) {
            if let TypeState::Later(module) = self.type_state(generator) {
                self.leave_to(literal, module);
                return None;
            }
            let TypeState::Known(ty) = self.type_state(generator) else {
                return None;
            };
            let item = generated_item(self.types, &ty)?;
            let [key, value] = self.types.tuple_parts(&item)?.try_into().ok()?;
            return Some(self.types.dictionary(key, value));
        }
        let parts: Vec<_> = pairs
            .filter_map(|pair| {
                let mut items = nodes(pair);
                Some((items.next()?, items.next()?))
            })
            .collect();
        let contract = expected.and_then(|expected| dictionary(self.types, &expected.ty));
        let origin = expected.and_then(|expected| expected.origin.clone());
        let key = self.dictionary_item(
            literal,
            parts.iter().map(|&(key, _)| key),
            contract.as_ref().map(|(key, _)| key),
            origin.clone(),
        )?;
        if expected.is_none()
            && self.defer_optional_peers(literal, parts.iter().map(|&(_, value)| value))
        {
            return None;
        }
        let value = self.dictionary_item(
            literal,
            parts.iter().map(|&(_, value)| value),
            contract.as_ref().map(|(_, value)| value),
            origin,
        )?;
        Some(self.types.dictionary(key, value))
    }

    fn dictionary_item(
        &mut self,
        owner: Node<'_>,
        items: impl IntoIterator<IntoIter: Clone, Item = Node<'a>>,
        expected: Option<&ValueType>,
        origin: Option<Range<u32>>,
    ) -> Option<ValueType> {
        let items = items.into_iter();
        let from = if expected.is_some() {
            ExpectedFrom::Place
        } else {
            ExpectedFrom::Peer
        };
        let first = items.clone().next()?;
        let (ty, origin) = if let Some(expected) = expected {
            (*expected, origin.or_else(|| Some(first.range())))
        } else {
            let (anchor, ty) = self.collection_anchor(first, items.clone().skip(1))?;
            (ty, Some(anchor.range()))
        };
        for item in items {
            if self.has_failure(item) || self.never(item) || !self.literal_context(item, Some(&ty))
            {
                if let TypeState::Failed(cause) = self.type_state(item) {
                    self.states.set(owner, TypeState::Failed(cause));
                }
                return None;
            }
            let actual = self.type_with_expected(item, Some(&ty), from).ok()?;
            if !self.types.same(actual, ty) {
                self.item_error(owner, item, &ty, &actual, origin);
                return None;
            }
        }
        Some(ty)
    }

    pub(super) fn collection_literal(
        &mut self,
        literal: Node<'a>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let expected =
            expected.filter(|expected| !matches!(expected.direct, Direct::Compound { .. }));
        if nodes(literal).any(|item| self.has_failure(item) || self.never(item)) {
            return None;
        }
        if literal.kind() == NodeKind::Tuple {
            return self.tuple_literal(literal, expected);
        }
        let supplied =
            expected.and_then(|expected| bracket_element(self.types, literal.kind(), &expected.ty));
        if let Some(generator) = nodes(literal)
            .next()
            .filter(|node| node.kind() == NodeKind::Generator)
        {
            let TypeState::Known(ty) = self.type_state(generator) else {
                return None;
            };
            let item = generated_item(self.types, &ty)?;
            if let Some(supplied) = supplied.as_ref()
                && !self.types.same(item, *supplied)
            {
                self.item_error(
                    literal,
                    nodes(generator).next()?,
                    supplied,
                    &item,
                    expected.and_then(|expected| expected.origin.clone()),
                );
                return None;
            }
            return Some(self.bracket_type(literal.kind(), item));
        }
        let mut items = nodes(literal);
        let anchor = items.next();
        let mut origin = expected.and_then(|expected| expected.origin.clone());
        let element = if let Some(ty) = supplied {
            ty
        } else if let Some(first) = anchor {
            let (anchor, first_ty) = self.collection_anchor(first, items)?;
            origin = Some(anchor.range());
            self.remember_list_default(literal, anchor, &first_ty);
            first_ty
        } else {
            return expected.map(|_| self.types.list(self.types.open_part()));
        };
        let from = if supplied.is_some() {
            ExpectedFrom::Place
        } else {
            ExpectedFrom::Peer
        };
        for item in nodes(literal) {
            if !self.literal_context(item, Some(&element)) {
                return None;
            }
            let actual = self.type_with_expected(item, Some(&element), from).ok()?;
            if !self.types.same(actual, element) {
                self.item_error(literal, item, &element, &actual, origin);
                return None;
            }
        }
        if supplied.is_none()
            && let TypeState::Later(module) = self.first_later(nodes(literal))
        {
            self.leave_to(literal, module);
            return None;
        }
        if let Some(expected) = expected
            && literal.kind() == NodeKind::List
            && let Some(count) = self.types.applied_part(&expected.ty, "array", 1)
        {
            let have = nodes(literal).count();
            let Some(count) = self.types.integer_argument(count) else {
                self.leave_to(literal, "M7");
                return None;
            };
            if count != have as u128 {
                self.length_error(literal, "Array", count, have);
                return None;
            }
            Some(expected.ty)
        } else {
            Some(self.bracket_type(literal.kind(), element))
        }
    }

    fn bracket_type(&self, kind: NodeKind, element: ValueType) -> ValueType {
        if kind == NodeKind::Set {
            self.types.apply("set", [element])
        } else {
            self.types.list(element)
        }
    }

    fn collection_anchor(
        &self,
        first: Node<'a>,
        rest: impl Iterator<Item = Node<'a>>,
    ) -> Option<(Node<'a>, ValueType)> {
        let TypeState::Known(first_type) = self.type_state(first) else {
            return None;
        };
        if self.literals.untyped(first).is_none() {
            return Some((first, first_type));
        }
        // A non-numeric item does not change where a heterogeneous collection starts.
        let mut floating_literal = None;
        for item in rest {
            let TypeState::Known(ty) = self.type_state(item) else {
                break;
            };
            if !numeric(&ty) {
                break;
            }
            if self.literals.untyped(item).is_none() {
                return Some((item, ty));
            }
            if integer_type(&ty).is_none() && floating_literal.is_none() {
                floating_literal = Some((item, ty));
            }
        }
        Some(floating_literal.unwrap_or((first, first_type)))
    }

    fn tuple_literal(
        &mut self,
        literal: Node<'a>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let expected_items = expected.and_then(|expected| self.types.tuple_parts(&expected.ty));
        let items: Vec<_> = nodes(literal).collect();
        let origin = expected.and_then(|expected| expected.origin.clone());
        if let Some(parts) = expected_items {
            if parts.len() != items.len() {
                self.length_error(literal, "Tuple", parts.len() as u128, items.len());
                return None;
            }
            let mut wrong = false;
            for (item, part) in items.into_iter().zip(parts) {
                if let Some(actual) = self.type_for_contract(item, &part)
                    && !self.types.same(actual, part)
                {
                    self.item_error(literal, item, &part, &actual, origin.clone());
                    wrong = true;
                }
            }
            return (!wrong).then(|| expected.expect("tuple annotation").ty);
        }
        if items.is_empty() {
            return Some(ValueType::UNIT);
        }
        let mut parts = Vec::with_capacity(items.len());
        for item in items {
            if !self.literal_context(item, None) {
                return None;
            }
            let TypeState::Known(item_type) = self.type_state(item) else {
                return None;
            };
            parts.push(item_type);
        }
        Some(self.types.apply("tuple", parts))
    }

    fn item_error(
        &mut self,
        owner: Node<'_>,
        item: Node<'_>,
        expected: &ValueType,
        actual: &ValueType,
        origin: Option<Range<u32>>,
    ) {
        let expected = *expected;
        let place = item.range();
        self.value_error(
            owner,
            [self.message_type(item, *actual)],
            move |body, [actual]| body.item_diagnostic(place, expected, actual, origin),
        );
    }

    fn item_diagnostic(
        &self,
        place: Range<u32>,
        expected: ValueType,
        actual: ValueType,
        origin: Option<Range<u32>>,
    ) -> Diagnostic {
        self.at_item(
            place,
            Diagnostic::error(
                "M2008",
                format!(
                    "Element has type {}, expected {}",
                    self.types.display(&actual),
                    self.types.display(&expected)
                ),
            ),
            origin,
        )
    }

    fn length_error(&mut self, item: Node<'_>, kind: &str, expected: u128, actual: usize) {
        let diagnostic = Diagnostic::error(
            "M2008",
            format!("{kind} needs {expected} items, found {actual}"),
        );
        let place = item.range();
        self.value_error(item, [], move |body, []| {
            body.at_item(place, diagnostic, None)
        });
    }

    fn at_item(
        &self,
        place: Range<u32>,
        diagnostic: Diagnostic,
        origin: Option<Range<u32>>,
    ) -> Diagnostic {
        let mut diagnostic = diagnostic.at(Span::new(self.source, place));
        if let Some(origin) = origin {
            diagnostic =
                diagnostic.with_related("Element type set here", Span::new(self.source, origin));
        }
        diagnostic
    }
}

fn has_collection_shape(types: &TypeNames<'_>, kind: NodeKind, ty: &ValueType) -> bool {
    match kind {
        NodeKind::List | NodeKind::Set => bracket_element(types, kind, ty).is_some(),
        NodeKind::Tuple => types.is_interned_tuple(ty),
        NodeKind::Dict => dictionary(types, ty).is_some(),
        _ => false,
    }
}
