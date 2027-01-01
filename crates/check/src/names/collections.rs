//! Type collection literals and compare their items to peer or declared types.

use super::{
    Body,
    arithmetic::numeric,
    calls::top_level,
    context::{Direct, Expected},
    indexing::dictionary,
    nodes,
};
use crate::states::TypeState;
use crate::{
    inference::{Pending, Shape},
    numbers::{Number, integer_type},
    types::{TypeNames, ValueType, scalar_type},
};
use report::{Diagnostic, Span};
use std::ops::Range;
use syntax::{Node, NodeKind};

/// A bracket literal that has no evidence for an element type yet.
pub(super) const EMPTY_LIST: &str = "list[?]";

/// A clash known from the list's nesting; later evidence can improve its wording.
pub(super) struct ItemClash<'a> {
    item: Node<'a>,
    origin: Option<Range<u32>>,
    wanted: ValueType,
    found: ValueType,
    open: Pending,
    open_is_item: bool,
}

pub(super) fn tuple_items(ty: &str) -> Option<impl Iterator<Item = &str>> {
    let items = ty.strip_prefix("tuple[")?.strip_suffix(']')?;
    Some(top_level(items, ',').map(str::trim))
}

fn array_items(ty: &str) -> Option<(&str, &str)> {
    let items = ty.strip_prefix("array[")?.strip_suffix(']')?;
    let mut parts = top_level(items, ',');
    Some((parts.next()?.trim(), parts.next()?.trim()))
}

pub(super) fn bracket_element(
    types: &TypeNames<'_>,
    kind: NodeKind,
    ty: &str,
) -> Option<ValueType> {
    match kind {
        NodeKind::List => types
            .list_element(ty)
            .or_else(|| array_items(ty).map(|(element, _)| element.into())),
        NodeKind::Set => Some(ty.strip_prefix("set[")?.strip_suffix(']')?.into()),
        _ => None,
    }
}

pub(super) fn generated_item(ty: &str) -> Option<&str> {
    ty.strip_prefix("generator[")?.strip_suffix(']')
}

pub(super) fn dictionary_generator(pair: Node<'_>) -> Option<Node<'_>> {
    (pair.kind() == NodeKind::Pair)
        .then(|| nodes(pair).nth(1))
        .flatten()
        .filter(|value| value.kind() == NodeKind::Generator)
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
    /// Join the item types of independently evaluated list values.
    pub(super) fn join_open_lists(&mut self, values: &[Node<'a>]) -> Option<Pending> {
        let pending = values
            .iter()
            .map(|&value| match self.type_state(value) {
                TypeState::Open(input) if self.inference.is_open_list(input) => Some(input),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let (&first, rest) = pending.split_first()?;
        rest.iter()
            .all(|&other| self.inference.unify_lists(first, other))
            .then_some(first)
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
                    .map(|(_, value)| (value, expected.origin.clone()))
            })
            .or_else(|| {
                items().find_map(|item| match self.type_state(item) {
                    TypeState::Known(ty) => Some((ty, Some(item.range()))),
                    _ => None,
                })
            });
        if let Some((ty, origin)) = context {
            for item in items() {
                self.apply_list_context(item, &ty, origin.clone());
            }
        } else {
            self.join_open_lists(&items().collect::<Vec<_>>());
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
            NodeKind::Dict if values.len() >= 2 => {
                let TypeState::Known(key) = self.type_state(values[0]) else {
                    return None;
                };
                Some(Shape::Dict(key, self.type_state(values[1])))
            }
            _ => None,
        }
    }

    pub(super) fn open_generator_list(
        &mut self,
        literal: Node<'a>,
        expected: Option<&Expected>,
        values: &[Node<'a>],
    ) -> bool {
        if literal.kind() != NodeKind::List
            || expected.is_some_and(|expected| self.types.list_element(&expected.ty).is_none())
            || !matches!(values, [only] if only.kind() == NodeKind::Generator)
        {
            return false;
        }
        let generator = values[0];
        let TypeState::Open(output) = self.type_state(generator) else {
            return false;
        };
        let Some(Shape::Generator(TypeState::Open(item))) = self.inference.shape(output) else {
            return false;
        };
        let item = *item;
        if !self.inference.is_open_list(item) {
            return false;
        }
        let list = self.inference.list_literal(literal);
        if !self.inference.nest(list, Some(item), generator) {
            return false;
        }
        self.remember_pending(literal, list);
        true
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
        let candidates = self.types.literal_targets(&expected.ty);
        let mut candidates = candidates
            .into_iter()
            .filter(|ty| ty != &expected.ty && has_collection_shape(self.types, node.kind(), ty));
        let first = candidates.next()?;
        let ty = match candidates.next() {
            None => first,
            Some(second) => std::iter::once(first.clone())
                .chain([second])
                .chain(candidates)
                .find(|ty| self.collection_candidate_fits(node, ty.clone()))
                .unwrap_or(first),
        };
        Some(expected.for_type(ty))
    }

    fn collection_candidate_fits(&self, node: Node<'_>, ty: ValueType) -> bool {
        let mut stack = vec![(node, ty)];
        while let Some((mut node, ty)) = stack.pop() {
            while node.kind() == NodeKind::Paren {
                let Some(inner) = nodes(node).next() else {
                    break;
                };
                node = inner;
            }
            if let Some(number) = Number::from_literal(node) {
                if !self
                    .types
                    .literal_targets(&ty)
                    .iter()
                    .any(|t| number.fits(t) == Some(true))
                {
                    return false;
                }
            } else if let Some(text) = super::members::string_literal(node) {
                if !self.types.literal_targets(&ty).iter().any(|t| {
                    t.as_ref() == "str"
                        || (t.as_ref() == "char" && super::members::one_scalar(text).is_some())
                }) {
                    return false;
                }
            } else if let Some(item) = bracket_element(self.types, node.kind(), &ty) {
                stack.extend(nodes(node).map(|node| (node, item.clone())));
            } else if node.kind() == NodeKind::Tuple
                && let Some(items) = tuple_items(&ty)
            {
                let items: Vec<_> = items.map(ValueType::from).collect();
                if items.len() != nodes(node).count() {
                    return false;
                }
                stack.extend(nodes(node).zip(items));
            } else if node.kind() == NodeKind::Dict
                && let Some((key, value)) = dictionary(self.types, &ty)
            {
                for pair in nodes(node) {
                    let mut parts = nodes(pair);
                    if let (Some(a), Some(b)) = (parts.next(), parts.next()) {
                        stack.extend([(a, key.clone()), (b, value.clone())]);
                    }
                }
            } else if node.kind() == NodeKind::Name
                && let Some(binding) = self.local(node.text())
                && let TypeState::Known(actual) = &binding.state
                && self.place_rule(actual, &ty, false) == super::rules::Rule::Refused
            {
                return false;
            }
        }
        true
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
                    wanted: ty.clone(),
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
                        (ty.clone(), self.open_list_clash(open, ty)?, open, true)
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
            self.item_clashes.push(conflict);
            true
        } else {
            false
        }
    }

    pub(super) fn report_item_clashes(&mut self) {
        for mut clash in std::mem::take(&mut self.item_clashes) {
            if self.inference.failed(clash.open) {
                continue;
            }
            if let Some(ty) = self.inference.known(clash.open) {
                if clash.open_is_item {
                    clash.found = ty;
                } else {
                    clash.wanted = ty;
                }
            }
            self.item_error(clash.item, &clash.wanted, &clash.found, clash.origin);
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
                array_items(&expected.ty).is_some()
                    || (items.is_empty()
                        && expected.constrains_list()
                        && scalar_type(&expected.ty))
            })
            || !items.iter().all(|&item| {
                matches!(self.type_state(item), TypeState::Open(input) if self.inference.is_open_list(input))
            })
        {
            return false;
        }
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
        key: Option<Node<'a>>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let value = nodes(node).next()?;
        let items = key.into_iter().chain([value]);
        if items.clone().any(|item| self.has_failure(item)) {
            self.mark_failed(node);
            return None;
        }
        if let TypeState::Later(module) = self.first_later(items.clone()) {
            self.leave_to(node, module);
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
                    [key],
                    contract.as_ref().map(|(key, _)| key.as_ref()),
                    origin.clone(),
                )?;
                let value_type = body.dictionary_item(
                    [value],
                    contract.as_ref().map(|(_, value)| value.as_ref()),
                    origin,
                )?;
                format!("tuple[{key_type}, {value_type}]").into()
            } else {
                let TypeState::Known(ty) = body.type_state(value) else {
                    return None;
                };
                ty
            };
            Some(format!("generator[{item}]").into())
        };
        if self.defer_value(node, items, result.clone()) {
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

    pub(super) fn dictionary_literal(
        &mut self,
        literal: Node<'a>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let mut pairs = nodes(literal).peekable();
        let Some(first) = pairs.peek().copied() else {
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
            let mut pair = tuple_items(generated_item(&ty)?)?;
            return Some(
                self.types
                    .dictionary(pair.next()?.into(), pair.next()?.into()),
            );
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
            parts.iter().map(|&(key, _)| key),
            contract.as_ref().map(|(key, _)| key.as_ref()),
            origin.clone(),
        )?;
        let value = self.dictionary_item(
            parts.iter().map(|&(_, value)| value),
            contract.as_ref().map(|(_, value)| value.as_ref()),
            origin,
        )?;
        Some(self.types.dictionary(key, value))
    }

    fn dictionary_item(
        &mut self,
        items: impl IntoIterator<IntoIter: Clone, Item = Node<'a>>,
        expected: Option<&str>,
        origin: Option<Range<u32>>,
    ) -> Option<ValueType> {
        let items = items.into_iter();
        let first = items.clone().next()?;
        let (ty, origin) = if let Some(expected) = expected {
            (expected.into(), origin.or_else(|| Some(first.range())))
        } else {
            let (anchor, ty) = self.collection_anchor(first, items.clone().skip(1))?;
            (ty, Some(anchor.range()))
        };
        for item in items {
            if self.has_failure(item) || self.never(item) || !self.literal_context(item, Some(&ty))
            {
                return None;
            }
            let actual = self.type_for_contract(item, &ty)?;
            if actual != ty {
                self.item_error(item, &ty, &actual, origin);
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
            let item = generated_item(&ty)?;
            if let Some(supplied) = supplied.as_deref()
                && item != supplied
            {
                self.item_error(
                    nodes(generator).next()?,
                    supplied,
                    item,
                    expected.and_then(|expected| expected.origin.clone()),
                );
                return None;
            }
            return Some(self.bracket_type(literal.kind(), item.into()));
        }
        let mut items = nodes(literal);
        let anchor = items.next();
        let mut origin = expected.and_then(|expected| expected.origin.clone());
        let element = if let Some(ty) = &supplied {
            ty.clone()
        } else if let Some(first) = anchor {
            let (anchor, first_ty) = self.collection_anchor(first, items)?;
            origin = Some(anchor.range());
            self.remember_list_default(literal, anchor, &first_ty);
            first_ty
        } else {
            return expected.map(|_| EMPTY_LIST.into());
        };
        for item in nodes(literal) {
            if !self.literal_context(item, Some(&element)) {
                return None;
            }
            let actual = self.type_for_contract(item, &element)?;
            if actual != element {
                self.item_error(item, &element, &actual, origin);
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
            && let Some((_, count)) = array_items(&expected.ty)
        {
            let have = nodes(literal).count();
            if let Some(count) = (Number {
                text: count,
                negative: false,
            })
            .integer_magnitude()
                && count != have as u128
            {
                self.length_error(literal, "Array", count, have);
                return None;
            }
            Some(expected.ty.clone())
        } else {
            Some(self.bracket_type(literal.kind(), element))
        }
    }

    fn bracket_type(&self, kind: NodeKind, element: ValueType) -> ValueType {
        if kind == NodeKind::Set {
            format!("set[{element}]").into()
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
        let expected_items = expected.and_then(|expected| tuple_items(&expected.ty));
        let items: Vec<_> = nodes(literal).collect();
        let origin = expected.and_then(|expected| expected.origin.clone());
        if let Some(parts) = expected_items {
            let parts: Vec<_> = parts.collect();
            if parts.len() != items.len() {
                self.length_error(literal, "Tuple", parts.len() as u128, items.len());
                return None;
            }
            let mut wrong = false;
            for (item, part) in items.into_iter().zip(parts) {
                if let Some(actual) = self.type_for_contract(item, part)
                    && actual.as_ref() != part
                {
                    self.item_error(item, part, &actual, origin.clone());
                    wrong = true;
                }
            }
            return (!wrong).then(|| expected.expect("tuple annotation").ty.clone());
        }
        if items.is_empty() {
            return Some("unit".into());
        }
        let mut ty = String::from("tuple[");
        for (index, item) in items.into_iter().enumerate() {
            if !self.literal_context(item, None) {
                return None;
            }
            if index != 0 {
                ty.push_str(", ");
            }
            let TypeState::Known(item_type) = self.type_state(item) else {
                return None;
            };
            ty.push_str(&item_type);
        }
        ty.push(']');
        Some(ty.into())
    }

    fn item_error(
        &mut self,
        item: Node<'_>,
        expected: &str,
        actual: &str,
        origin: Option<Range<u32>>,
    ) {
        let diagnostic = Diagnostic::error(
            "M2008",
            format!("Element has type {actual}, expected {expected}"),
        );
        self.literal_item_error(item, diagnostic, origin);
    }

    fn length_error(&mut self, item: Node<'_>, kind: &str, expected: u128, actual: usize) {
        let diagnostic = Diagnostic::error(
            "M2008",
            format!("{kind} needs {expected} items, found {actual}"),
        );
        self.literal_item_error(item, diagnostic, None);
    }

    fn literal_item_error(
        &mut self,
        item: Node<'_>,
        diagnostic: Diagnostic,
        origin: Option<Range<u32>>,
    ) {
        let mut diagnostic = diagnostic.at(Span::new(self.source, item.range()));
        if let Some(origin) = origin {
            diagnostic =
                diagnostic.with_related("Element type set here", Span::new(self.source, origin));
        }
        self.checked.diagnostics.push(diagnostic);
    }
}

fn has_collection_shape(types: &TypeNames<'_>, kind: NodeKind, ty: &str) -> bool {
    match kind {
        NodeKind::List | NodeKind::Set => bracket_element(types, kind, ty).is_some(),
        NodeKind::Tuple => tuple_items(ty).is_some(),
        NodeKind::Dict => dictionary(types, ty).is_some(),
        _ => false,
    }
}
