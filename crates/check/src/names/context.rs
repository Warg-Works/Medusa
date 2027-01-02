//! Route expected types through value positions before visiting their operands.

use super::{
    Body, annotated_value,
    collections::{bracket_element, dictionary_generator},
    indexing::dictionary,
    nodes, tokens, words,
};
use crate::states::TypeState;
use crate::types::{TypeNames, ValueType};
use std::{collections::HashMap, ops::Range};
use syntax::{Element, Node, NodeKind, Token};

/// An expectation and the rule for a literal at the root of the expression.
#[derive(Clone)]
pub(super) struct Expected {
    pub(super) ty: ValueType,
    pub(super) direct: Direct,
    pub(super) origin: Option<Range<u32>>,
}

/// Whether a candidate type comes from a placement contract or a neighbouring value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExpectedFrom {
    Place,
    Peer,
}

/// Arithmetic selects its direct operands with knowledge of the other operand.
#[derive(Clone)]
pub(super) enum Direct {
    Literal,
    Operand,
    Compound { count: bool },
    Append,
}

/// Which immediate children take an expected type.
pub(super) enum Route {
    One(usize),
    All,
    Except(usize),
    Items(HashMap<usize, ValueType>),
}

impl Route {
    pub(super) fn expected(&self, node: Node<'_>, expected: &Expected) -> Option<Expected> {
        match self {
            Self::One(id) if *id == node.id() => Some(expected.clone()),
            Self::All => Some(expected.clone()),
            Self::Except(id) if *id != node.id() => Some(expected.clone()),
            Self::Items(types) => Some(expected.for_type(*types.get(&node.id())?)),
            _ => None,
        }
    }
}

impl Expected {
    pub(super) fn literal(ty: ValueType) -> Self {
        Self {
            ty,
            direct: Direct::Literal,
            origin: None,
        }
    }

    pub(super) fn at(mut self, origin: Range<u32>) -> Self {
        self.origin = Some(origin);
        self
    }

    pub(super) fn constrains_list(&self) -> bool {
        matches!(self.direct, Direct::Literal | Direct::Append)
    }

    pub(super) fn for_type(&self, ty: ValueType) -> Self {
        Self {
            ty,
            direct: Direct::Literal,
            origin: self.origin.clone(),
        }
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn child_context(
        &self,
        parent: Node<'a>,
        binding: Option<Token<'a>>,
        inherited: Option<&Expected>,
        result: Option<&Expected>,
        expression_body: Option<Node<'a>>,
        match_suite: bool,
    ) -> Option<(Route, Expected)> {
        use NodeKind::*;
        Some(match parent.kind() {
            Field | Constant | Parameter => {
                let (annotation, value) = annotated_value(parent)?;
                if !self
                    .types
                    .known_annotation(annotation, |name| self.local(name).is_some())
                {
                    return None;
                }
                (
                    Route::One(value.id()),
                    Expected::literal(self.types.annotation(annotation)?)
                        .at(words(parent).last()?.range()),
                )
            }
            Function => (Route::One(expression_body?.id()), result?.clone()),
            Return => (Route::One(nodes(parent).next()?.id()), result?.clone()),
            Break => (
                Route::One(nodes(parent).next()?.id()),
                self.break_context()?,
            ),
            Assignment => {
                let (target, operator, rhs) = assignment(parent)?;
                if target.kind() != Name {
                    return None;
                }
                let local = self.local(target.text())?;
                let TypeState::Known(ty) = local.state.resolve(&self.inference) else {
                    return None;
                };
                let direct = match operator.text() {
                    "=" if binding.is_some() => Direct::Literal,
                    op => compound(op)?,
                };
                let origin = match &local.state {
                    TypeState::Open(input) if self.inference.shape(*input).is_some() => {
                        self.inference.nested_evidence_place(*input)
                    }
                    _ => None,
                }
                .or_else(|| local.type_origin.or(local.origin).map(Token::range));
                (Route::One(rhs.id()), Expected { ty, direct, origin })
            }
            Paren if nodes(parent).all(|node| node.kind() != Generator) => {
                (Route::All, operand(inherited)?)
            }
            Prefix
                if tokens(parent)
                    .next()
                    .is_some_and(|token| token.text() == "~") =>
            {
                let ty = propagated(inherited)?;
                crate::types::integer_layout(ty)?;
                (Route::All, Expected::literal(*ty))
            }
            Prefix
                if tokens(parent)
                    .next()
                    .is_some_and(|token| matches!(token.text(), "+" | "-")) =>
            {
                (Route::All, operand(inherited)?)
            }
            Binary if tokens(parent).all(|token| matches!(token.text(), "+" | "-" | "*")) => {
                (Route::All, operand(inherited)?)
            }
            Conditional => (
                Route::Except(nodes(parent).nth(1)?.id()),
                inherited?.for_type(*propagated(inherited)?),
            ),
            Match => (
                Route::One(nodes(parent).find(|child| child.kind() == Suite)?.id()),
                inherited?.for_type(*propagated(inherited)?),
            ),
            Suite if match_suite => (Route::All, inherited?.clone()),
            Arm if tokens(parent).any(|token| token.text() == "=>") => {
                (Route::One(nodes(parent).last()?.id()), inherited?.clone())
            }
            List | Set => (
                Route::All,
                inherited?.for_type(bracket_element(
                    self.types,
                    parent.kind(),
                    propagated(inherited)?,
                )?),
            ),
            Dict => (Route::All, inherited?.for_type(*propagated(inherited)?)),
            Pair => {
                if let Some(generator) = dictionary_generator(parent) {
                    (Route::One(generator.id()), inherited?.clone())
                } else {
                    let mut parts = nodes(parent);
                    return dictionary_context(self.types, parts.next()?, parts.next(), inherited);
                }
            }
            Tuple => {
                let kinds = self.types.tuple_parts(propagated(inherited)?)?;
                let items = nodes(parent)
                    .zip(kinds)
                    .map(|(item, ty)| (item.id(), ty))
                    .collect();
                (Route::Items(items), inherited?.clone())
            }
            Generator => (Route::One(nodes(parent).next()?.id()), inherited?.clone()),
            Arguments | Argument => (Route::One(nodes(parent).next()?.id()), inherited?.clone()),
            _ => return None,
        })
    }
}

pub(super) fn dictionary_context(
    types: &TypeNames<'_>,
    key: Node<'_>,
    value: Option<Node<'_>>,
    inherited: Option<&Expected>,
) -> Option<(Route, Expected)> {
    let (key_type, value_type) = dictionary(types, propagated(inherited)?)?;
    let types = HashMap::from([(key.id(), key_type), (value?.id(), value_type)]);
    Some((Route::Items(types), inherited?.clone()))
}

fn operand(inherited: Option<&Expected>) -> Option<Expected> {
    Some(Expected {
        ty: *propagated(inherited)?,
        direct: Direct::Operand,
        origin: inherited?.origin.clone(),
    })
}

fn propagated(inherited: Option<&Expected>) -> Option<&ValueType> {
    let expected = inherited?;
    (!matches!(expected.direct, Direct::Compound { .. })).then_some(&expected.ty)
}

pub(super) fn compound(operator: &str) -> Option<Direct> {
    let op = operator.strip_suffix('=')?;
    super::arithmetic::arithmetic_action(op)?;
    Some(Direct::Compound {
        count: matches!(op, "<<" | ">>" | "**"),
    })
}

pub(super) fn assignment(node: Node<'_>) -> Option<(Node<'_>, Token<'_>, Node<'_>)> {
    let mut parts = node.children();
    match (parts.next()?, parts.next()?, parts.next()?) {
        (Element::Node(target), Element::Token(op), Element::Node(rhs)) => Some((target, op, rhs)),
        _ => None,
    }
}

/// The two direct type/value children introduced by `->` and `=` respectively.
pub(super) fn function_values(function: Node<'_>) -> (Option<Node<'_>>, Option<Node<'_>>) {
    let mut result = None;
    let mut body = None;
    let mut last_token = "";
    for part in function.children() {
        match part {
            Element::Token(token) => last_token = token.text(),
            Element::Node(node) => {
                match last_token {
                    "->" if !matches!(node.kind(), NodeKind::Suite | NodeKind::Contract) => {
                        result = Some(node);
                    }
                    "=" => body = Some(node),
                    _ => {}
                }
                last_token = "";
            }
        }
    }
    (result, body)
}

/// A written result is not the implicit unit result when the parser could not read it.
pub(super) fn damaged_result(function: Node<'_>, result: Option<Node<'_>>, errors: &[u32]) -> bool {
    let Some(arrow) = tokens(function).find(|token| token.text() == "->") else {
        return false;
    };
    if result.is_none_or(|node| node.kind() == NodeKind::Error) {
        return true;
    }
    // Recovery can leave an unexpected token outside the parsed type.
    let start = arrow.range().end;
    let end = function
        .children()
        .find_map(|part| match part {
            Element::Node(node) if matches!(node.kind(), NodeKind::Suite | NodeKind::Contract) => {
                Some(node.range().start)
            }
            Element::Token(token) if token.text() == "=" && token.range().start >= start => {
                Some(token.range().start)
            }
            _ => None,
        })
        .unwrap_or_else(|| function.range().end);
    crate::syntax_error_in(start..end.saturating_add(1), errors)
}
