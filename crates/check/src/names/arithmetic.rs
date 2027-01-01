//! Select a lossless common scalar type without widening either source binding.

use super::{Body, bits::integer_bits, flow::BlockId, nodes, rules::Rule, tokens, words};
use crate::states::{Failure, TypeState};
use crate::{
    inference::Pending,
    scalar::{Integer, Known},
    types::{ValueType, integer_layout as integer_type},
};
use report::{Diagnostic, Span};
use syntax::{Element, Node, NodeKind, Token};

/// An arithmetic prefix whose check must run even if an operand stays open.
pub(super) struct WaitingPrefix<'a> {
    node: Node<'a>,
    peer: Option<Node<'a>>,
    expected: Option<ValueType>,
    output: Pending,
    block: BlockId,
    reachable: bool,
}

impl<'a> Body<'a, '_> {
    /// The integer arithmetic policies are built-ins only when the name is visible.
    pub(super) fn arithmetic_policy(&mut self, node: Node<'a>) -> Option<ValueType> {
        let mut parts = nodes(node);
        let base = parts.next().filter(|part| part.kind() == NodeKind::Name)?;
        let name = base.text();
        if !matches!(name, "checked" | "wrapping" | "saturating") {
            return None;
        }
        let member = parts
            .next()
            .filter(|part| part.kind() == NodeKind::Member)?;
        let name_token = words(member).next()?;
        let method = name_token.text();
        super::builtins::policy(name, method)?;
        let args = parts
            .next()
            .filter(|part| part.kind() == NodeKind::Arguments)?;
        if self.has_failure(args) {
            return None;
        }
        let mut supplied = nodes(args);
        let a = supplied.next()?;
        let b = supplied.next();
        let common = if let Some(b) = b {
            if matches!(method, "pow" | "shl" | "shr") {
                self.literal_context(a, None);
                self.literal_context(b, None);
                let TypeState::Known(ty) = self.type_state(a) else {
                    return None;
                };
                ty
            } else {
                let (a_ty, b_ty) = self.numeric_call_types(a, b)?;
                let Some(common) =
                    common_type(&a_ty, &b_ty).filter(|ty| integer_type(ty).is_some())
                else {
                    self.reject(
                        node,
                        Diagnostic::error(
                            "M2011",
                            format!(
                                "{method} needs a common integer type for {} and {}",
                                self.types.display(&a_ty),
                                self.types.display(&b_ty)
                            ),
                        )
                        .at(Span::new(self.source, name_token.range())),
                    );
                    return None;
                };
                common
            }
        } else {
            let TypeState::Known(ty) = self.type_state(a) else {
                return None;
            };
            ty
        };
        if name == "checked" {
            return Some(
                self.types
                    .apply("result", [common, self.types.named("ArithmeticError")]),
            );
        }
        if parts.next().is_none() {
            let lhs = self.known_value(a);
            let rhs = b.and_then(|b| self.known_value(b));
            self.remember_value(node, policy_value(name, method, &common, lhs, rhs));
        }
        Some(common)
    }

    pub(super) fn numeric_call_types(
        &mut self,
        a: Node<'_>,
        b: Node<'_>,
    ) -> Option<(ValueType, ValueType)> {
        let (TypeState::Known(a_ty), TypeState::Known(b_ty)) =
            (self.type_state(a), self.type_state(b))
        else {
            return None;
        };
        let (a_literal, b_literal) = (
            self.literals.untyped(a).is_some(),
            self.literals.untyped(b).is_some(),
        );
        if a_literal && !self.contextualize_operand(a, &a_ty, (!b_literal).then_some(&b_ty)) {
            return None;
        }
        let TypeState::Known(a_ty) = self.type_state(a) else {
            return None;
        };
        if b_literal && !self.contextualize_operand(b, &b_ty, Some(&a_ty)) {
            return None;
        }
        let TypeState::Known(b_ty) = self.type_state(b) else {
            return None;
        };
        Some((a_ty, b_ty))
    }

    pub(super) fn check_arithmetic(
        &mut self,
        node: Node<'a>,
        expected: Option<ValueType>,
        reachable: bool,
    ) -> Option<ValueType> {
        let mut operands = nodes(node);
        if let (Some(left), Some(right), Some(operator)) =
            (operands.next(), operands.next(), tokens(node).next())
            && self.reject_list_binary(node, operator, left, right)
        {
            return None;
        }
        if tokens(node).all(|token| arithmetic_action(token.text()).is_some())
            && let Some((index, first_open)) = nodes(node)
                .enumerate()
                .find(|&(_, node)| matches!(self.type_state(node), TypeState::Open(_)))
        {
            let peer = (index >= 2
                && nodes(node)
                    .take(index)
                    .all(|operand| self.literals.untyped(operand).is_some()))
            .then_some(first_open);
            let late_expected = expected;
            self.defer_value(node, nodes(node), move |body| {
                body.run_value_check(node, |body| {
                    body.arithmetic_with_peer(node, peer, late_expected.as_ref(), reachable)
                })
            });
            if index >= 2
                && let TypeState::Open(output) = self.states.at(node)
            {
                self.arithmetic_prefixes.push(WaitingPrefix {
                    node,
                    peer,
                    expected,
                    output,
                    block: self.block,
                    reachable,
                });
            }
            for operand in nodes(node) {
                self.literals.hold(operand);
            }
            return None;
        }
        self.arithmetic_type(node, expected.as_ref(), reachable)
    }

    pub(super) fn reject_list_binary(
        &mut self,
        expression: Node<'a>,
        operator: Token<'a>,
        left: Node<'a>,
        right: Node<'a>,
    ) -> bool {
        let op = operator.text().trim_end_matches('=');
        if (self.open_list_shape(left).is_none() && self.open_list_shape(right).is_none())
            || arithmetic_action(op).is_none()
        {
            return false;
        }
        let [Some(a), Some(b)] = [left, right].map(|value| self.known_or_list_shape(value)) else {
            return false;
        };
        if self.operator_rule(op, &a, Some(&b), |a, b| {
            binary_requirement(op, a, b.expect("binary operand")).is_none()
        }) != Rule::Refused
        {
            return false;
        }
        let Some(expected) = binary_requirement(op, &a, &b) else {
            return false;
        };
        self.report_list_operands([left, right]);
        let cause = self.value_operator_type_error(operator, expected, (left, a), (right, b));
        self.mark_failed(expression, cause);
        true
    }

    pub(super) fn check_unsettled_prefixes(&mut self) {
        let block = self.block;
        for prefix in std::mem::take(&mut self.arithmetic_prefixes) {
            if !matches!(self.type_state(prefix.node), TypeState::Open(_)) {
                continue;
            }
            self.block = prefix.block;
            self.late_slot = Some(prefix.output);
            self.arithmetic_with_peer(
                prefix.node,
                prefix.peer,
                prefix.expected.as_ref(),
                prefix.reachable,
            );
            self.late_slot = None;
        }
        self.block = block;
    }

    fn arithmetic_with_peer(
        &mut self,
        node: Node<'a>,
        peer: Option<Node<'a>>,
        expected: Option<&ValueType>,
        reachable: bool,
    ) -> Option<ValueType> {
        let peer = peer.and_then(|peer| match self.type_state(peer) {
            TypeState::Known(ty) if numeric(&ty) => Some(ty),
            _ => None,
        });
        self.arithmetic_type(node, peer.as_ref().or(expected), reachable)
    }

    fn arithmetic_type(
        &mut self,
        node: Node<'a>,
        expected: Option<&ValueType>,
        reachable: bool,
    ) -> Option<ValueType> {
        let mut elements = node.children();
        let Some(Element::Node(first)) = elements.next() else {
            return None;
        };
        let mut left = first;
        let TypeState::Known(mut ty) = self.type_state(first) else {
            return None;
        };
        let mut known = None;
        let mut first_pair = true;
        let mut value_failed = false;
        while let (Some(Element::Token(operator)), Some(Element::Node(right))) =
            (elements.next(), elements.next())
        {
            arithmetic_action(operator.text())?;
            let TypeState::Known(right_ty) = self.type_state(right) else {
                return None;
            };
            if self.has_failure(left) || self.has_failure(right) {
                return None;
            }
            let op = operator.text();
            let integer_pair = integer_type(&ty).is_some() && integer_type(&right_ty).is_some();
            if op == "@"
                || (integer_bits(op) && !integer_pair)
                || !numeric(&ty)
                || !numeric(&right_ty)
            {
                ty = self.binary_result(
                    node,
                    operator,
                    first_pair.then_some(left),
                    right,
                    &ty,
                    &right_ty,
                )?;
                first_pair = false;
                known = None;
                left = right;
                continue;
            }
            let left_literal = first_pair && self.literals.untyped(left).is_some();
            let right_literal = self.literals.untyped(right).is_some();
            let preserve_base = matches!(op, "<<" | ">>") || (op == "**" && integer_pair);
            let expected = expected.map(arithmetic_input).filter(|expected| {
                numeric(expected)
                    && match operator.text() {
                        "/" => float(&ty).is_some() || float(&right_ty).is_some(),
                        "//" | "%" | "<<" | ">>" | "&" | "|" | "^" => {
                            integer_type(expected).is_some()
                        }
                        "**" if preserve_base => integer_type(expected).is_some(),
                        _ => true,
                    }
            });
            let left_context = if preserve_base {
                expected
            } else if !right_literal {
                Some(arithmetic_input(&right_ty))
            } else {
                expected.or_else(|| float(&right_ty).map(|_| right_ty))
            };
            if left_literal {
                if !self.contextualize_operand(left, &ty, left_context.as_ref()) {
                    return None;
                }
                let TypeState::Known(settled) = self.type_state(left) else {
                    return None;
                };
                ty = settled;
            }
            if right_literal {
                let left_context = arithmetic_input(&ty);
                let context = if preserve_base {
                    None
                } else if left_literal && expected.is_some_and(|ty| float(&ty).is_some()) {
                    expected
                } else {
                    Some(left_context)
                };
                if !self.contextualize_operand(right, &right_ty, context.as_ref()) {
                    return None;
                }
            }
            let TypeState::Known(right_ty) = self.type_state(right) else {
                return None;
            };
            let common = self.binary_result(
                node,
                operator,
                first_pair.then_some(left),
                right,
                &ty,
                &right_ty,
            )?;
            if first_pair {
                known = self.known_value(first);
            }
            if !value_failed {
                match self.binary_value(
                    known,
                    self.known_value(right),
                    &common,
                    operator,
                    reachable,
                ) {
                    Ok(result) => known = result,
                    Err(stop) => {
                        known = None;
                        value_failed = true;
                        self.states.set(node, TypeState::checked(Err(stop)));
                    }
                }
            }
            ty = common;
            first_pair = false;
            left = right;
        }
        self.remember_value(node, known);
        (!first_pair).then_some(ty)
    }

    pub(super) fn binary_result(
        &mut self,
        expression: Node<'a>,
        operator: Token<'_>,
        left: Option<Node<'a>>,
        right: Node<'a>,
        a: &ValueType,
        b: &ValueType,
    ) -> Option<ValueType> {
        let op = operator.text().trim_end_matches('=');
        let action = arithmetic_action(op)?;
        if let Some(expected) = binary_requirement(op, a, b) {
            if let Rule::Later(module) = self.operator_rule(op, a, Some(b), |a, b| {
                binary_requirement(op, a, b.expect("binary operand")).is_none()
            }) {
                self.leave_to(expression, module);
                if let Some(left) = left {
                    self.literals.hold(left);
                }
                self.literals.hold(right);
            } else {
                let cause = self.operator_type_error(operator, expected, a, b);
                self.mark_failed(expression, cause);
            }
            return None;
        }
        if op == "+" && *a == ValueType::STR && *b == ValueType::STR {
            return Some(ValueType::STR);
        }
        let integers = integer_type(a).is_some() && integer_type(b).is_some();
        if matches!(op, "<<" | ">>") || (op == "**" && integers) {
            return Some(*a);
        }
        common_type(&arithmetic_input(a), &arithmetic_input(b)).or_else(|| {
            let cause = self.promotion_error(action, operator, left, right, a, b);
            self.mark_failed(expression, cause);
            None
        })
    }

    pub(super) fn binary_value(
        &mut self,
        a: Option<Known>,
        b: Option<Known>,
        ty: &ValueType,
        operator: Token<'_>,
        reachable: bool,
    ) -> Result<Option<Known>, crate::states::Stop> {
        let op = operator.text().trim_end_matches('=');
        if integer_bits(op) || op == "**" {
            self.known_bits(a, b, ty, operator, reachable)
        } else {
            self.known_arithmetic(a, b, ty, operator, reachable)
        }
    }

    fn contextualize_operand(
        &mut self,
        node: Node<'_>,
        default: &ValueType,
        context: Option<&ValueType>,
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
        self.origins.get(&node.id()).copied()
    }

    pub(super) fn promotion_error(
        &mut self,
        action: &str,
        operator: Token<'_>,
        left: Option<Node<'a>>,
        right: Node<'a>,
        a: &ValueType,
        b: &ValueType,
    ) -> Failure {
        let (a, b) = (self.types.display(a), self.types.display(b));
        let mut error = Diagnostic::error(
            "M2011",
            format!("{action} {a} and {b} could lose precision"),
        )
        .at(Span::new(self.source, operator.range()))
        .with_cause(format!(
            "No permitted common type represents all values of {a} and {b}."
        ))
        .with_help("Convert an operand explicitly to the type you intend to use.");
        for (node, label) in [
            (left, "Left operand declared here"),
            (Some(right), "Right operand declared here"),
        ] {
            if let Some(origin) = node.and_then(|node| self.operand_origin(node)) {
                error = error.with_related(label, Span::new(self.source, origin.range()));
            }
        }
        self.report_error(error)
    }
}

fn policy_value(
    policy: &str,
    method: &str,
    ty: &ValueType,
    a: Option<Known>,
    b: Option<Known>,
) -> Option<Known> {
    let (signed, width) = integer_type(ty)?;
    let Known::Integer(a) = a? else { return None };
    let (a, b, op) = if method == "neg" {
        (Integer::new(0, false), a, "-")
    } else {
        let Known::Integer(b) = b? else { return None };
        (
            a,
            b,
            match method {
                "add" => "+",
                "sub" => "-",
                "mul" => "*",
                _ => return None,
            },
        )
    };
    let result = if policy == "wrapping" {
        let bits = match op {
            "+" => a.bits().wrapping_add(b.bits()),
            "-" => a.bits().wrapping_sub(b.bits()),
            _ => a.bits().wrapping_mul(b.bits()),
        };
        Integer::from_bits(bits, signed, width)
    } else {
        a.bounded_arithmetic(b, op, signed, width)?
            .unwrap_or_else(|limit| limit)
    };
    Some(Known::Integer(result))
}

fn binary_requirement(op: &str, a: &ValueType, b: &ValueType) -> Option<&'static str> {
    let integers = integer_type(a).is_some() && integer_type(b).is_some();
    if op == "@" {
        Some("tensor, vector or matrix operands")
    } else if (integer_bits(op) || matches!(op, "//" | "%")) && !integers {
        Some("integer operands")
    } else if op == "+" && *a == ValueType::STR && *b == ValueType::STR {
        None
    } else if !numeric(a) || !numeric(b) {
        Some(if op == "+" {
            "numeric operands or two strings"
        } else {
            "numeric operands"
        })
    } else if op == "/" && integers {
        Some("a floating operand")
    } else {
        None
    }
}

pub(super) fn arithmetic_action(operator: &str) -> Option<&'static str> {
    Some(match operator {
        "+" => "Adding",
        "-" => "Subtracting",
        "*" => "Multiplying",
        "@" => "Multiplying tensors",
        "/" | "//" => "Dividing",
        "%" => "Taking the remainder of",
        "**" => "Raising a power of",
        "<<" | ">>" | "&" | "|" | "^" => "Combining",
        _ => return None,
    })
}

fn signed_prefix(node: Node<'_>) -> bool {
    node.kind() == NodeKind::Prefix
        && tokens(node)
            .next()
            .is_some_and(|token| matches!(token.text(), "+" | "-"))
}

pub(super) fn arithmetic_input(ty: &ValueType) -> ValueType {
    match *ty {
        ValueType::F8E4M3FN | ValueType::F8E5M2 => ValueType::F32,
        ty => ty,
    }
}

pub(super) fn numeric(ty: &ValueType) -> bool {
    integer_type(ty).is_some() || float(&arithmetic_input(ty)).is_some()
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

fn float(ty: &ValueType) -> Option<FloatFormat> {
    let (precision, max_exponent) = match *ty {
        ValueType::F16 => (11, 15),
        ValueType::BF16 => (8, 127),
        ValueType::F32 => (24, 127),
        ValueType::F64 => (53, 1023),
        _ => return None,
    };
    Some(FloatFormat {
        precision,
        max_exponent,
    })
}

pub(super) fn common_type(left: &ValueType, right: &ValueType) -> Option<ValueType> {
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
            [
                ValueType::I8,
                ValueType::I16,
                ValueType::I32,
                ValueType::I64,
                ValueType::I128,
            ][index]
        } else {
            [
                ValueType::U8,
                ValueType::U16,
                ValueType::U32,
                ValueType::U64,
                ValueType::U128,
            ][index]
        });
    }
    // f16 and bf16 are incomparable, but an already floating operand rules out
    // at least one of them. The remaining candidates are ordered by inclusion.
    [
        ValueType::F16,
        ValueType::BF16,
        ValueType::F32,
        ValueType::F64,
    ]
    .into_iter()
    .find(|candidate| {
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
