//! Select a lossless common scalar type without widening either source binding.

use super::{Body, annotated_value, nodes, tokens};
use crate::{numbers::integer_type, types::ValueType};
use report::{Diagnostic, Span};
use syntax::{Element, Node, NodeKind, Token};

impl<'a> Body<'a, '_> {
    pub(super) fn arithmetic_context(
        &self,
        parent: Node<'a>,
        binding: Option<Token<'a>>,
        inherited: Option<ValueType>,
    ) -> Option<(Option<usize>, ValueType)> {
        let (target, ty) = match parent.kind() {
            NodeKind::Field | NodeKind::Constant => {
                let (annotation, value) = annotated_value(parent)?;
                (Some(value.id()), self.types.annotation(annotation)?)
            }
            NodeKind::Assignment => (None, self.local(binding?.text())?.ty.clone()?),
            NodeKind::Paren => (None, inherited?),
            NodeKind::Prefix if signed_prefix(parent) => (None, inherited?),
            NodeKind::Binary => inherited
                .filter(|_| {
                    // Integer expressions inside division cannot become floating operands
                    // just because the enclosing result has a floating type.
                    tokens(parent).all(|token| matches!(token.text(), "+" | "-" | "*"))
                })
                .map(|ty| (None, ty))?,
            _ => return None,
        };
        numeric(&ty).then_some((target, ty))
    }

    pub(super) fn arithmetic_type(
        &mut self,
        node: Node<'a>,
        expected: Option<&str>,
        reachable: bool,
    ) -> Option<ValueType> {
        let mut elements = node.children();
        let Some(Element::Node(first)) = elements.next() else {
            return None;
        };
        let mut left = first;
        let mut ty = self.expression_type(first)?;
        let mut known = None;
        let mut first_pair = true;
        while let (Some(Element::Token(operator)), Some(Element::Node(right))) =
            (elements.next(), elements.next())
        {
            let action = match operator.text() {
                "+" => "Adding",
                "-" => "Subtracting",
                "*" => "Multiplying",
                "/" => "Dividing",
                _ => return None,
            };
            let right_ty = self.expression_type(right)?;
            if self.failed.contains(&left.id())
                || self.failed.contains(&right.id())
                || !numeric(&ty)
                || !numeric(&right_ty)
            {
                return None;
            }
            let left_literal = first_pair && self.literals.untyped(left).is_some();
            let right_literal = self.literals.untyped(right).is_some();
            let expected = expected.map(arithmetic_input).filter(|_| {
                operator.text() != "/" || float(&ty).is_some() || float(&right_ty).is_some()
            });
            let left_context = if !right_literal {
                Some(arithmetic_input(&right_ty))
            } else {
                expected.or_else(|| float(&right_ty).map(|_| right_ty.as_ref()))
            };
            if left_literal {
                if !self.contextualize_operand(left, &ty, left_context) {
                    return None;
                }
                ty = self.expression_type(left)?;
            }
            if right_literal {
                let left_context = arithmetic_input(&ty);
                let context = if left_literal && expected.is_some_and(|ty| float(ty).is_some()) {
                    expected
                } else {
                    Some(left_context)
                };
                if !self.contextualize_operand(right, &right_ty, context) {
                    return None;
                }
            }
            let right_ty = self.expression_type(right)?;
            let Some(common) = common_type(arithmetic_input(&ty), arithmetic_input(&right_ty))
            else {
                let mut error = Diagnostic::error(
                    "M2011",
                    format!("{action} {ty} and {right_ty} could lose precision"),
                )
                .at(Span::new(self.source, operator.range()))
                .with_cause(format!(
                    "No permitted common type represents all values of {ty} and {right_ty}."
                ))
                .with_help("Convert an operand explicitly to the type you intend to use.");
                if let Some(origin) = first_pair.then(|| self.operand_origin(left)).flatten() {
                    error = error.with_related(
                        "Left operand declared here",
                        Span::new(self.source, origin.range()),
                    );
                }
                if let Some(origin) = self.operand_origin(right) {
                    error = error.with_related(
                        "Right operand declared here",
                        Span::new(self.source, origin.range()),
                    );
                }
                self.checked.diagnostics.push(error);
                return None;
            };
            if operator.text() == "/" && float(common).is_none() {
                // Integer operands of `/` are handled by division checking.
                return None;
            }
            if first_pair {
                known = self.known_value(first);
            }
            known =
                self.known_arithmetic(known, self.known_value(right), common, operator, reachable);
            ty = common.into();
            first_pair = false;
            left = right;
        }
        self.remember_value(node, known);
        (!first_pair).then_some(ty)
    }

    fn contextualize_operand(
        &mut self,
        node: Node<'_>,
        default: &str,
        context: Option<&str>,
    ) -> bool {
        // A fractional literal is never implicitly converted to integer.
        let context = context.filter(|ty| float(default).is_none() || float(ty).is_some());
        self.literal_context(node, context)
    }

    fn operand_origin(&self, mut node: Node<'a>) -> Option<Token<'a>> {
        while node.kind() == NodeKind::Paren || signed_prefix(node) {
            node = nodes(node).next()?;
        }
        if node.kind() != NodeKind::Name {
            return None;
        }
        let name = node.text();
        match self.local(name) {
            Some(binding) => binding.origin,
            None => self.headers.get(name).map(|header| header.first),
        }
    }
}

fn signed_prefix(node: Node<'_>) -> bool {
    node.kind() == NodeKind::Prefix
        && tokens(node)
            .next()
            .is_some_and(|token| matches!(token.text(), "+" | "-"))
}

fn arithmetic_input(ty: &str) -> &str {
    match ty {
        "f8e4m3fn" | "f8e5m2" => "f32",
        _ => ty,
    }
}

fn numeric(ty: &str) -> bool {
    integer_type(ty).is_some() || float(arithmetic_input(ty)).is_some()
}

/// The parts of a binary floating format needed to compare its value set.
struct FloatFormat {
    precision: u32,
    max_exponent: i32,
}

impl FloatFormat {
    fn contains(&self, other: &Self) -> bool {
        let min_subnormal = |format: &Self| 2 - format.max_exponent - format.precision as i32;
        self.precision >= other.precision
            && self.max_exponent >= other.max_exponent
            && min_subnormal(self) <= min_subnormal(other)
    }
}

fn float(ty: &str) -> Option<FloatFormat> {
    let (precision, max_exponent) = match ty {
        "f16" => (11, 15),
        "bf16" => (8, 127),
        "f32" => (24, 127),
        "f64" => (53, 1023),
        _ => return None,
    };
    Some(FloatFormat {
        precision,
        max_exponent,
    })
}

fn common_type(left: &str, right: &str) -> Option<&'static str> {
    if let (Some((a_signed, a_width)), Some((b_signed, b_width))) =
        (integer_type(left), integer_type(right))
    {
        let signed = a_signed || b_signed;
        let required = (a_width + u32::from(signed && !a_signed))
            .max(b_width + u32::from(signed && !b_signed));
        let (index, _) = [8, 16, 32, 64, 128]
            .into_iter()
            .enumerate()
            .find(|&(_, width)| {
                width >= required && (width < 128 || a_width == 128 || b_width == 128)
            })?;
        return Some(if signed {
            ["i8", "i16", "i32", "i64", "i128"][index]
        } else {
            ["u8", "u16", "u32", "u64", "u128"][index]
        });
    }
    // f16 and bf16 are incomparable, but an already floating operand rules out
    // at least one of them. The remaining candidates are ordered by inclusion.
    ["f16", "bf16", "f32", "f64"].into_iter().find(|candidate| {
        let format = float(candidate).expect("a floating candidate");
        [left, right].into_iter().all(|operand| {
            if let Some(source) = float(operand) {
                format.contains(&source)
            } else if let Some((signed, width)) = integer_type(operand) {
                format.precision >= width - u32::from(signed)
                    && format.max_exponent >= width as i32 - 1
            } else {
                false
            }
        })
    })
}
