//! Type collection literals and compare their items to peer or declared types.

use super::{
    Body,
    arithmetic::numeric,
    calls::top_level,
    context::{Direct, Expected},
    list_element, nodes,
};
use crate::{
    numbers::{Number, integer_type},
    types::ValueType,
};
use report::{Diagnostic, Span};
use std::ops::Range;
use syntax::{Node, NodeKind};

/// A bracket literal that has no evidence for an element type yet.
pub(super) const EMPTY_LIST: &str = "list[?]";

pub(super) fn tuple_items(ty: &str) -> Option<impl Iterator<Item = &str>> {
    let items = ty.strip_prefix("tuple[")?.strip_suffix(']')?;
    Some(top_level(items, ',').map(str::trim))
}

fn array_items(ty: &str) -> Option<(&str, &str)> {
    let items = ty.strip_prefix("array[")?.strip_suffix(']')?;
    let mut parts = top_level(items, ',');
    Some((parts.next()?.trim(), parts.next()?.trim()))
}

pub(super) fn bracket_element(kind: NodeKind, ty: &str) -> Option<&str> {
    match kind {
        NodeKind::List => list_element(ty).or_else(|| array_items(ty).map(|(element, _)| element)),
        NodeKind::Set => ty.strip_prefix("set[")?.strip_suffix(']'),
        _ => None,
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn collection_literal(
        &mut self,
        literal: Node<'a>,
        expected: Option<&Expected>,
    ) -> Option<ValueType> {
        let expected =
            expected.filter(|expected| !matches!(expected.direct, Direct::Compound { .. }));
        if nodes(literal).any(|item| self.failed.contains(&item.id()) || self.never(item)) {
            return None;
        }
        if literal.kind() == NodeKind::Tuple {
            return self.tuple_literal(literal, expected);
        }
        let supplied = expected.and_then(|expected| bracket_element(literal.kind(), &expected.ty));
        let mut items = nodes(literal).filter(|item| {
            !self.list_shapes.contains_key(&item.id()) || self.expression_type(*item).is_some()
        });
        let anchor = items.next();
        let mut origin = expected.and_then(|expected| expected.origin.clone());
        let element = if let Some(ty) = supplied {
            ValueType::from(ty)
        } else if let Some(first) = anchor {
            let mut first_ty = self.expression_type(first)?;
            let mut anchor = first;
            if self.literals.untyped(first).is_some() {
                // An untyped number can agree with a typed numeric peer. A
                // non-numeric item does not change where a heterogeneous list starts.
                let mut floating_literal = None;
                for item in items {
                    let Some(ty) = self.expression_type(item).filter(|ty| numeric(ty)) else {
                        break;
                    };
                    if self.literals.untyped(item).is_none() {
                        anchor = item;
                        first_ty = ty;
                        floating_literal = None;
                        break;
                    }
                    if integer_type(&ty).is_none() && floating_literal.is_none() {
                        floating_literal = Some((item, ty));
                    }
                }
                if let Some((item, ty)) = floating_literal {
                    anchor = item;
                    first_ty = ty;
                }
            }
            origin = Some(anchor.range());
            first_ty
        } else {
            // Only a place that asks for a type can reject an empty list here.
            // Everywhere else it stays open, so that inference can settle it.
            if literal.kind() == NodeKind::List {
                let depth = nodes(literal)
                    .filter_map(|item| self.list_shapes.get(&item.id()))
                    .map(|(_, depth)| *depth)
                    .max()
                    .unwrap_or(0)
                    + 1;
                self.list_shapes.insert(literal.id(), (literal, depth));
            }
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
        if let Some(expected) = expected
            && literal.kind() == NodeKind::List
            // A comprehension does not say how many items it yields.
            && nodes(literal).all(|item| item.kind() != NodeKind::Generator)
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
            let kind = if literal.kind() == NodeKind::Set {
                "set"
            } else {
                "list"
            };
            Some(format!("{kind}[{element}]").into())
        }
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
            ty.push_str(&self.expression_type(item)?);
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
