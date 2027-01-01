//! Evaluate known scalar operations at their selected width.

use crate::numbers::{Number, integer_type, small_float};
use std::{cmp::Ordering, fmt};

/// A compile-time scalar value; absence is distinct from a Boolean false or NaN.
#[derive(Clone, Copy)]
pub(super) enum Known {
    Bool(bool),
    Integer(Integer),
    Float(f64),
}

/// Signed magnitude represents both the complete i128 and u128 ranges.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Integer {
    pub(super) magnitude: u128,
    pub(super) negative: bool,
}

impl Integer {
    pub(super) fn new(magnitude: u128, negative: bool) -> Self {
        Self {
            magnitude,
            negative: magnitude != 0 && negative,
        }
    }

    fn negate(self) -> Self {
        Self::new(self.magnitude, !self.negative)
    }

    fn add(self, rhs: Self) -> Option<Self> {
        if self.negative == rhs.negative {
            Some(Self::new(
                self.magnitude.checked_add(rhs.magnitude)?,
                self.negative,
            ))
        } else if self.magnitude >= rhs.magnitude {
            Some(Self::new(self.magnitude - rhs.magnitude, self.negative))
        } else {
            Some(Self::new(rhs.magnitude - self.magnitude, rhs.negative))
        }
    }

    pub(super) fn max(signed: bool, width: u32) -> Self {
        Self::new(u128::MAX >> (128 - width + u32::from(signed)), false)
    }

    pub(super) fn min(signed: bool, width: u32) -> Self {
        Self::new(if signed { 1u128 << (width - 1) } else { 0 }, signed)
    }

    pub(super) fn bits(self) -> u128 {
        if self.negative {
            self.magnitude.wrapping_neg()
        } else {
            self.magnitude
        }
    }

    pub(super) fn from_bits(bits: u128, signed: bool, width: u32) -> Self {
        let mask = u128::MAX >> (128 - width);
        let bits = bits & mask;
        if signed && bits >> (width - 1) != 0 {
            Self::new(bits.wrapping_neg() & mask, true)
        } else {
            Self::new(bits, false)
        }
    }

    /// Return the result or the boundary it would cross.
    pub(super) fn bounded_arithmetic(
        self,
        rhs: Self,
        operator: &str,
        signed: bool,
        width: u32,
    ) -> Option<Result<Self, Self>> {
        let (result, negative) = match operator {
            "+" => (self.add(rhs), self.negative),
            "-" => (self.add(rhs.negate()), self.negative),
            "*" => {
                let negative = self.negative != rhs.negative;
                (
                    self.magnitude
                        .checked_mul(rhs.magnitude)
                        .map(|n| Self::new(n, negative)),
                    negative,
                )
            }
            _ => return None,
        };
        let (min, max) = (Self::min(signed, width), Self::max(signed, width));
        Some(match result {
            Some(result) if result < min => Err(min),
            Some(result) if result > max => Err(max),
            Some(result) => Ok(result),
            None => Err(if negative { min } else { max }),
        })
    }
    /// Divide magnitudes without forming a signed quotient for a remainder.
    pub(super) fn divide(self, rhs: Self, floor: bool, remainder: bool) -> Self {
        let rem = self.magnitude % rhs.magnitude;
        let different_signs = self.negative != rhs.negative;
        let adjust = floor && different_signs && rem != 0;
        if remainder {
            if adjust {
                Self::new(rhs.magnitude - rem, rhs.negative)
            } else {
                Self::new(rem, self.negative)
            }
        } else {
            // A nonzero remainder implies the divisor's magnitude is > 1.
            Self::new(
                self.magnitude / rhs.magnitude + u128::from(adjust),
                different_signs,
            )
        }
    }
}

impl Ord for Integer {
    fn cmp(&self, rhs: &Self) -> Ordering {
        match (self.negative, rhs.negative) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (true, true) => rhs.magnitude.cmp(&self.magnitude),
            (false, false) => self.magnitude.cmp(&rhs.magnitude),
        }
    }
}

impl PartialOrd for Integer {
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
        Some(self.cmp(rhs))
    }
}

impl fmt::Display for Integer {
    fn fmt(&self, writer: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            writer.write_str("-")?;
        }
        write!(writer, "{}", self.magnitude)
    }
}

impl Known {
    pub(super) fn number(number: Number<'_>, ty: &str) -> Option<Self> {
        if number.fits(ty) != Some(true) {
            return None;
        }
        if integer_type(ty).is_some() {
            Some(Self::Integer(Integer::new(
                number.integer_magnitude()?,
                number.negative,
            )))
        } else {
            Some(Self::Float(number.rounded_float(ty)?))
        }
    }

    pub(super) fn boolean(self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(value),
            _ => None,
        }
    }

    fn as_float(self) -> Option<f64> {
        match self {
            Self::Float(value) => Some(value),
            Self::Integer(value) => {
                let magnitude = value.magnitude as f64;
                Some(if value.negative {
                    -magnitude
                } else {
                    magnitude
                })
            }
            Self::Bool(_) => None,
        }
    }

    pub(super) fn compare(self, rhs: Self, operator: &str) -> Option<bool> {
        let order = match (self, rhs) {
            (Self::Integer(lhs), Self::Integer(rhs)) => Some(lhs.cmp(&rhs)),
            (Self::Float(_), Self::Float(_) | Self::Integer(_))
            | (Self::Integer(_), Self::Float(_)) => self.as_float()?.partial_cmp(&rhs.as_float()?),
            (Self::Bool(lhs), Self::Bool(rhs)) if matches!(operator, "==" | "!=") => {
                Some(lhs.cmp(&rhs))
            }
            _ => return None,
        };
        Some(match operator {
            "==" => order == Some(Ordering::Equal),
            "!=" => order != Some(Ordering::Equal),
            "<" => order == Some(Ordering::Less),
            ">" => order == Some(Ordering::Greater),
            "<=" => matches!(order, Some(Ordering::Less | Ordering::Equal)),
            ">=" => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
            _ => return None,
        })
    }

    pub(super) fn negate(self, ty: &str) -> Result<Option<Self>, String> {
        Ok(match self {
            Self::Bool(_) => None,
            Self::Float(value) => Some(Self::Float(-value)),
            Self::Integer(value) => {
                let Some((signed, width)) = integer_type(ty) else {
                    return Ok(None);
                };
                let result = value.negate();
                let (min, max) = (Integer::min(signed, width), Integer::max(signed, width));
                if result < min {
                    return Err(format!("-({value}) falls below the {ty} minimum of {min}"));
                }
                if result > max {
                    return Err(format!("-({value}) exceeds the {ty} maximum of {max}"));
                }
                Some(Self::Integer(result))
            }
        })
    }

    pub(super) fn arithmetic(
        self,
        rhs: Self,
        operator: &str,
        ty: &str,
    ) -> Result<Option<Self>, String> {
        if let Some((signed, width)) = integer_type(ty) {
            let (Self::Integer(a), Self::Integer(b)) = (self, rhs) else {
                return Ok(None);
            };
            return match a.bounded_arithmetic(b, operator, signed, width) {
                Some(Ok(value)) => Ok(Some(Self::Integer(value))),
                Some(Err(bound)) => {
                    let (limit, side) = if bound == Integer::min(signed, width) {
                        ("falls below the", "minimum")
                    } else {
                        ("exceeds the", "maximum")
                    };
                    Err(format!("{a} {operator} {b} {limit} {ty} {side} of {bound}"))
                }
                None => Ok(None),
            };
        }
        let (Some(a), Some(b)) = (self.as_float(), rhs.as_float()) else {
            return Ok(None);
        };
        let value = if ty == "f32" {
            let (a, b) = (a as f32, b as f32);
            f64::from(match operator {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" => a / b,
                _ => return Ok(None),
            })
        } else {
            // Narrow inputs and a binary64 intermediate suffice for correct
            // rounding here: products fit exactly and division does not
            // approach a nonexact midpoint at binary64 precision.
            let value = match operator {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" => a / b,
                _ => return Ok(None),
            };
            small_float(value, ty, None)
        };
        Ok(Some(Self::Float(value)))
    }
}
