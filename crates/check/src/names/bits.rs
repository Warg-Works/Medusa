//! Check bitwise operators, shifts and integer powers at the selected width.

use super::Body;
use crate::{
    scalar::{Integer, Known},
    states::Stop,
    types::{ValueType, builtin_name, integer_layout as integer_type},
};
use report::{Diagnostic, Span};
use syntax::Token;

pub(super) fn integer_bits(operator: &str) -> bool {
    matches!(operator, "&" | "|" | "^" | "<<" | ">>")
}

impl Body<'_, '_> {
    pub(super) fn known_bits(
        &mut self,
        left: Option<Known>,
        right: Option<Known>,
        ty: &ValueType,
        operator: Token<'_>,
        reachable: bool,
    ) -> Result<Option<Known>, Stop> {
        let Some((signed, width)) = integer_type(ty) else {
            return Ok(None);
        };
        let op = operator.text().trim_end_matches('=');
        let shift = matches!(op, "<<" | ">>");
        if let Some(Known::Integer(count)) = right
            && ((shift && (count.negative || count.magnitude >= u128::from(width)))
                || (op == "**" && count.negative))
        {
            if reachable {
                let (code, message) = if shift {
                    (
                        "M2016",
                        format!(
                            "Shift count {count} is outside 0 through {} for {}",
                            width - 1,
                            builtin_name(ty)
                        ),
                    )
                } else {
                    (
                        "M2017",
                        format!("Integer exponent {count} must not be negative"),
                    )
                };
                self.checked.diagnostics.push(
                    Diagnostic::error(code, message).at(Span::new(self.source, operator.range())),
                );
                return Err(Stop::UNCLASSIFIED_FAILURE);
            }
            return Ok(None);
        }
        let (Some(Known::Integer(a)), Some(Known::Integer(b))) = (left, right) else {
            if reachable && (shift || op == "**") {
                self.guard_operation(operator.range(), *ty);
            }
            return Ok(None);
        };
        let result = match op {
            "&" => Some(Integer::from_bits(a.bits() & b.bits(), signed, width)),
            "|" => Some(Integer::from_bits(a.bits() | b.bits(), signed, width)),
            "^" => Some(Integer::from_bits(a.bits() ^ b.bits(), signed, width)),
            ">>" => Some(if a.negative {
                Integer::from_bits(((a.bits() as i128) >> b.magnitude) as u128, signed, width)
            } else {
                Integer::from_bits(a.magnitude >> b.magnitude, signed, width)
            }),
            "<<" => a
                .bounded_arithmetic(
                    Integer::new(1u128 << b.magnitude, false),
                    "*",
                    signed,
                    width,
                )
                .and_then(Result::ok),
            "**" => power(a, b.magnitude, signed, width),
            _ => return Ok(None),
        };
        if result.is_none() && reachable {
            self.checked.diagnostics.push(
                Diagnostic::error(
                    "M2012",
                    format!("{a} {op} {b} is outside the range of {}", builtin_name(ty)),
                )
                .at(Span::new(self.source, operator.range())),
            );
            return Err(Stop::UNCLASSIFIED_FAILURE);
        }
        Ok(result.map(Known::Integer))
    }
}

fn power(mut factor: Integer, mut exponent: u128, signed: bool, width: u32) -> Option<Integer> {
    let mut result = Integer::new(1, false);
    while exponent != 0 {
        if exponent & 1 != 0 {
            result = result
                .bounded_arithmetic(factor, "*", signed, width)?
                .ok()?;
        }
        exponent >>= 1;
        if exponent != 0 {
            factor = factor
                .bounded_arithmetic(factor, "*", signed, width)?
                .ok()?;
        }
    }
    Some(result)
}
