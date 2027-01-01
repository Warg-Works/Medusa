//! Apply scalar conversion modes to exact literals and known typed values.

use crate::{
    numbers::{Number, float_max, integer_float, integer_type, small_float},
    scalar::{Integer, Known},
};
use std::cmp::Ordering;

/// The policy on a plain cast, with the omitted policy kept distinct.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    Round,
    Floor,
    Ceil,
    Truncate,
    Wrap,
    Saturate,
}

impl Mode {
    pub(super) fn named(word: &str) -> Option<Self> {
        Some(match word {
            "round" => Self::Round,
            "floor" => Self::Floor,
            "ceil" => Self::Ceil,
            "truncate" => Self::Truncate,
            "wrap" => Self::Wrap,
            "saturate" => Self::Saturate,
            _ => return None,
        })
    }

    fn increment(self, negative: bool, whole: u128, fraction: bool, halves: Ordering) -> bool {
        match self {
            Self::Round => halves.is_gt() || (halves.is_eq() && whole & 1 != 0),
            Self::Floor => negative && fraction,
            Self::Ceil => !negative && fraction,
            _ => false,
        }
    }
}

pub(super) fn needs_mode(
    literal: Option<Number<'_>>,
    value: Option<Known>,
    from: &str,
    to: &str,
) -> bool {
    if integer_type(to).is_none() {
        return false;
    }
    if let Some(number) = literal {
        return number.fractional() && number.decimal_integer().1;
    }
    match value {
        Some(Known::Float(value)) => value.is_finite() && value.fract() != 0.0,
        None => float_max(from).is_some(),
        _ => false,
    }
}

pub(super) fn literal_cast(number: Number<'_>, mode: Mode, to: &str) -> Option<Known> {
    if let Some((signed, width)) = integer_type(to) {
        if mode == Mode::Wrap {
            let integer = Integer::new(number.low_integer_bits(), number.negative);
            return Some(Known::Integer(wrap(integer, signed, width)));
        }
        let (whole, fraction, halves) = if number.fractional() {
            number.decimal_integer()
        } else {
            (number.integer_magnitude(), false, Ordering::Less)
        };
        return bounded_int(
            whole,
            number.negative,
            fraction,
            halves,
            mode,
            signed,
            width,
        );
    }
    let max = float_max(to)?;
    let rounded = number.rounded_float(to)?;
    bounded_float(rounded, max, mode)
}

pub(super) fn value_cast(value: Known, mode: Mode, to: &str) -> Option<Known> {
    if let Some((signed, width)) = integer_type(to) {
        let (whole, negative, fraction, halves) = match value {
            Known::Integer(n) if mode == Mode::Wrap => {
                return Some(Known::Integer(wrap(n, signed, width)));
            }
            Known::Integer(n) => (Some(n.magnitude), n.negative, false, Ordering::Less),
            Known::Float(n) if n.is_finite() => {
                let abs = n.abs();
                let whole = (abs < 2.0f64.powi(128)).then_some(abs as u128);
                let tail = abs.fract();
                (
                    whole,
                    n.is_sign_negative(),
                    tail != 0.0,
                    tail.partial_cmp(&0.5)?,
                )
            }
            _ => return None,
        };
        return bounded_int(whole, negative, fraction, halves, mode, signed, width);
    }
    let max = float_max(to)?;
    let rounded = match value {
        Known::Integer(n) => {
            let abs = integer_float(n.magnitude, to)?;
            if n.negative { -abs } else { abs }
        }
        Known::Float(n) if n.is_nan() || (n.is_infinite() && to != "f8e4m3fn") => {
            return Some(Known::Float(n));
        }
        Known::Float(n) if n.is_infinite() => return None,
        Known::Float(n) if to == "f32" => f64::from(n as f32),
        Known::Float(n) => small_float(n, to, None),
        Known::Bool(_) => return None,
    };
    bounded_float(rounded, max, mode)
}

fn bounded_float(rounded: f64, max: f64, mode: Mode) -> Option<Known> {
    if rounded.abs() > max {
        (mode == Mode::Saturate).then(|| Known::Float(max.copysign(rounded)))
    } else {
        Some(Known::Float(rounded))
    }
}

fn bounded_int(
    whole: Option<u128>,
    negative: bool,
    fraction: bool,
    halves: Ordering,
    mode: Mode,
    signed: bool,
    width: u32,
) -> Option<Known> {
    let (min, max) = (Integer::min(signed, width), Integer::max(signed, width));
    let endpoint = if negative { min } else { max };
    if mode == Mode::Saturate
        && (whole.is_none_or(|n| n > endpoint.magnitude || (n == endpoint.magnitude && fraction)))
    {
        return Some(Known::Integer(endpoint));
    }
    if fraction && matches!(mode, Mode::Plain | Mode::Saturate) {
        return None;
    }
    let whole = whole?;
    let value = Integer::new(
        whole.checked_add(u128::from(
            mode.increment(negative, whole, fraction, halves),
        ))?,
        negative,
    );
    (value >= min && value <= max).then_some(Known::Integer(value))
}

pub(super) fn wrap(value: Integer, signed: bool, width: u32) -> Integer {
    let mask = u128::MAX >> (128 - width);
    let bits = if value.negative {
        value.magnitude.wrapping_neg()
    } else {
        value.magnitude
    } & mask;
    if signed && bits >> (width - 1) != 0 {
        Integer::new(bits.wrapping_neg() & mask, true)
    } else {
        Integer::new(bits, false)
    }
}
