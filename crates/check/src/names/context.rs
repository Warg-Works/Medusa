//! Route expected types through value positions before visiting their operands.

use super::{Body, annotated_value, list_element, nodes, tokens};
use crate::types::ValueType;
use std::ops::Range;
use syntax::{Element, Node, NodeKind, Token};

/// An expectation and the rule for a literal at the root of the expression.
#[derive(Clone)]
pub(super) struct Expected {
    pub(super) ty: ValueType,
    pub(super) direct: Direct,
}

/// Arithmetic selects its direct operands with knowledge of the other operand.
#[derive(Clone)]
pub(super) enum Direct {
    Literal,
    Operand,
    Compound { count: bool },
    Append(Option<Range<u32>>),
}

/// Which immediate children take an expected type.
pub(super) enum Route {
    One(usize),
    All,
    Except(usize),
}

impl Route {
    pub(super) fn includes(&self, node: Node<'_>) -> bool {
        match *self {
            Self::One(id) => id == node.id(),
            Self::All => true,
            Self::Except(id) => id != node.id(),
        }
    }
}

impl Expected {
    pub(super) fn literal(ty: ValueType) -> Self {
        Self {
            ty,
            direct: Direct::Literal,
        }
    }
}

impl<'a> Body<'a, '_> {
    pub(super) fn child_context(
        &self,
        parent: Node<'a>,
        binding: Option<Token<'a>>,
        inherited: Option<&Expected>,
        result_type: Option<&ValueType>,
        expression_body: Option<Node<'a>>,
        match_suite: bool,
    ) -> Option<(Route, Expected)> {
        use NodeKind::*;
        Some(match parent.kind() {
            Field | Constant | Parameter => {
                let (annotation, value) = annotated_value(parent)?;
                (
                    Route::One(value.id()),
                    Expected::literal(self.types.annotation(annotation)?),
                )
            }
            Function => (
                Route::One(expression_body?.id()),
                Expected::literal(result_type?.clone()),
            ),
            Return => (
                Route::One(nodes(parent).next()?.id()),
                Expected::literal(result_type?.clone()),
            ),
            Assignment => {
                let (target, operator, rhs) = assignment(parent)?;
                if target.kind() != Name {
                    return None;
                }
                let local = self.local(target.text())?;
                let ty = local
                    .ty
                    .clone()
                    .or_else(|| self.inference.known(local.pending?))?;
                let direct = match operator.text() {
                    "=" if binding.is_some() => Direct::Literal,
                    op => compound(op)?,
                };
                (Route::One(rhs.id()), Expected { ty, direct })
            }
            Paren => (Route::All, operand(inherited)?),
            Prefix
                if tokens(parent)
                    .next()
                    .is_some_and(|token| token.text() == "~") =>
            {
                let ty = propagated(inherited)?;
                crate::numbers::integer_type(ty)?;
                (Route::All, Expected::literal(ty.clone()))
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
                Expected::literal(propagated(inherited)?.clone()),
            ),
            Match => (
                Route::One(nodes(parent).find(|child| child.kind() == Suite)?.id()),
                Expected::literal(propagated(inherited)?.clone()),
            ),
            Suite if match_suite => (Route::All, inherited?.clone()),
            Arm if tokens(parent).any(|token| token.text() == "=>") => {
                (Route::One(nodes(parent).last()?.id()), inherited?.clone())
            }
            List => (
                Route::All,
                Expected::literal(list_element(propagated(inherited)?)?.into()),
            ),
            Arguments | Argument => (Route::One(nodes(parent).next()?.id()), inherited?.clone()),
            _ => return None,
        })
    }
}

fn operand(inherited: Option<&Expected>) -> Option<Expected> {
    Some(Expected {
        ty: propagated(inherited)?.clone(),
        direct: Direct::Operand,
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
                    "->" => result = Some(node),
                    "=" => body = Some(node),
                    _ => {}
                }
                last_token = "";
            }
        }
    }
    (result, body)
}
