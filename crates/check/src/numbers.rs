//! Check exact scalar literal magnitudes before defaulting or rounding.

use crate::{
    names::{nodes, tokens},
    types::scalar_name,
};
use std::cmp::Ordering;
use syntax::{Node, NodeKind, TokenKind};

/// A literal's unsigned spelling with its sign applied separately.
#[derive(Clone, Copy)]
pub(super) struct Number<'a> {
    pub(super) text: &'a str,
    pub(super) negative: bool,
}

impl<'a> Number<'a> {
    pub(super) fn from_literal(mut node: Node<'a>) -> Option<Self> {
        let mut negative = false;
        if node.kind() == NodeKind::Prefix {
            match tokens(node).next()?.text() {
                "-" => negative = true,
                "+" => {}
                _ => return None,
            }
            node = nodes(node).next()?;
        }
        if node.kind() != NodeKind::Literal {
            return None;
        }
        let token = tokens(node)
            .next()
            .filter(|token| token.kind() == TokenKind::Number)?;
        Some(Self {
            text: token.text(),
            negative,
        })
    }

    pub(super) fn default_type(self) -> &'static str {
        if self.fractional() { "f64" } else { "i64" }
    }

    pub(super) fn integer_magnitude(self) -> Option<u128> {
        if self.fractional() {
            return None;
        }
        let n = self.magnitude()?;
        (n.len <= 2).then(|| u128::from(n.low_first[0]) | (u128::from(n.low_first[1]) << 64))
    }

    pub(super) fn rounded_float(self, ty: &str) -> Option<f64> {
        let value = if self.fractional() {
            let text = self.text.replace('_', "");
            match ty {
                "f64" => text.parse().ok()?,
                "f32" => f64::from(text.parse::<f32>().ok()?),
                _ => small_float(text.parse().ok()?, ty, Some(&text)),
            }
        } else {
            // `fits` established that this integer is exactly representable.
            let n = self.magnitude()?;
            n.low_first[..n.len].iter().rev().fold(0.0, |value, &limb| {
                value * 18446744073709551616.0 + limb as f64
            })
        };
        Some(if self.negative { -value } else { value })
    }

    fn fractional(self) -> bool {
        integer_digits(self.text).0 == 10 && self.text.contains(['.', 'e', 'E'])
    }

    pub(super) fn fits(self, ty: &str) -> Option<bool> {
        let ty = scalar_name(ty);
        if let Some((signed, width)) = integer_type(ty) {
            return Some(
                !self.fractional()
                    && self
                        .magnitude()
                        .is_some_and(|n| n.fits_int(signed, width, self.negative)),
            );
        }
        let (precision, exponent, limit) = float_format(ty)?;
        Some(if self.fractional() {
            let order = compare_decimals(self.text, limit);
            order.is_lt() || (ty == "f8e4m3fn" && order.is_eq())
        } else {
            self.magnitude()
                .is_some_and(|n| n.exact_float(precision, exponent, ty == "f8e4m3fn"))
        })
    }

    fn magnitude(self) -> Option<Magnitude> {
        let (radix, digits) = integer_digits(self.text);
        let mut n = Magnitude::zero();
        for digit in digits.chars().filter(|&ch| ch != '_') {
            n.push(radix, digit.to_digit(radix)?)?;
        }
        Some(n)
    }
}

pub(super) fn small_float(value: f64, ty: &str, decimal: Option<&str>) -> f64 {
    let (precision, min_normal, max_exponent) = match ty {
        "f8e4m3fn" => (4, -6, 8),
        "f8e5m2" => (3, -14, 15),
        "f16" => (11, -14, 15),
        "bf16" => (8, -126, 127),
        _ => return value,
    };
    if !value.is_finite() || value == 0.0 {
        return value;
    }
    let abs = value.abs();
    let exponent = ((abs.to_bits() >> 52) & 0x7ff) as i32 - 1023;
    if exponent > max_exponent {
        return f64::INFINITY.copysign(value);
    }
    let step = f64::from_bits(((1023 + exponent.max(min_normal) + 1 - precision) as u64) << 52);
    let scaled = abs / step;
    let lower = scaled.floor();
    let rounded = if let Some(text) = decimal
        && scaled - lower == 0.5
    {
        // Only a binary64 result exactly on a narrow-format midpoint can hide
        // which side the source decimal was on. All such midpoints terminate
        // within 134 decimal places (the bf16 midpoint between zero and min).
        let midpoint = format!("{abs:.134}");
        match compare_decimals(text, &midpoint) {
            Ordering::Less => lower,
            Ordering::Greater => lower + 1.0,
            Ordering::Equal => scaled.round_ties_even(),
        }
    } else {
        scaled.round_ties_even()
    } * step;
    if rounded >= f64::from_bits(((1024 + max_exponent) as u64) << 52) {
        f64::INFINITY.copysign(value)
    } else {
        rounded.copysign(value)
    }
}

pub(super) fn integer_type(ty: &str) -> Option<(bool, u32)> {
    let (sign, width) = ty.split_at_checked(1)?;
    let width = width.parse().ok()?;
    (matches!(sign, "i" | "u") && matches!(width, 8 | 16 | 32 | 64 | 128))
        .then_some((sign == "i", width))
}

fn integer_digits(text: &str) -> (u32, &str) {
    if let Some(digits) = text.strip_prefix("0x") {
        (16, digits)
    } else if let Some(digits) = text.strip_prefix("0o") {
        (8, digits)
    } else if let Some(digits) = text.strip_prefix("0b") {
        (2, digits)
    } else {
        (10, text)
    }
}

/// At most 1024 magnitude bits, the widest exponent range accepted by a host scalar.
struct Magnitude {
    low_first: [u64; 16],
    len: usize,
}

impl Magnitude {
    fn zero() -> Self {
        Self {
            low_first: [0; 16],
            len: 0,
        }
    }

    fn push(&mut self, radix: u32, digit: u32) -> Option<()> {
        let mut carry = u128::from(digit);
        for limb in &mut self.low_first[..self.len] {
            let next = u128::from(*limb) * u128::from(radix) + carry;
            *limb = next as u64;
            carry = next >> 64;
        }
        if carry != 0 {
            *self.low_first.get_mut(self.len)? = carry as u64;
            self.len += 1;
        }
        Some(())
    }

    fn bits(&self) -> u32 {
        self.low_first[..self.len]
            .last()
            .map_or(0, |high| self.len as u32 * 64 - high.leading_zeros())
    }

    fn trailing_zeros(&self) -> u32 {
        self.low_first[..self.len]
            .iter()
            .enumerate()
            .find_map(|(index, limb)| {
                (*limb != 0).then_some(index as u32 * 64 + limb.trailing_zeros())
            })
            .unwrap_or(u32::MAX)
    }

    fn fits_int(&self, signed: bool, width: u32, negative: bool) -> bool {
        let bits = self.bits();
        match (signed, negative) {
            (true, false) => bits < width,
            (true, true) => bits < width || (bits == width && self.trailing_zeros() == width - 1),
            (false, false) => bits <= width,
            (false, true) => bits == 0,
        }
    }

    fn exact_float(&self, precision: u32, exponent: u32, finite_fp8: bool) -> bool {
        let bits = self.bits();
        bits <= exponent + 1
            && bits.saturating_sub(precision) <= self.trailing_zeros()
            && (!finite_fp8 || self.low_first[0] <= 448)
    }
}

// The decimal overflow boundary is the midpoint between the largest finite
// value and the next magnitude at the same precision. IEEE formats round a
// tie there toward overflow; finite E4M3's midpoint rounds back to 448.
fn float_format(ty: &str) -> Option<(u32, u32, &'static str)> {
    Some(match ty {
        "f8e4m3fn" => (4, 8, "464"),
        "f8e5m2" => (3, 15, "61440"),
        "f16" => (11, 15, "65520"),
        "bf16" => (8, 127, "339617752923046005526922703901628039168"),
        "f32" => (24, 127, "340282356779733661637539395458142568448"),
        "f64" => (
            53,
            1023,
            concat!(
                "179769313486231580793728971405303415079934132710037826936173778980",
                "444968292764750946649017977587207096330286416692887910946555547851",
                "940402630657488671505820681908902000708383676273854845817711531764",
                "475730270069855571366959622842914819860834936475292719074168444365",
                "510704342711559699508093042880177904174497792",
            ),
        ),
        _ => return None,
    })
}

fn significant_decimal(text: &str) -> (i64, impl Iterator<Item = u8> + '_) {
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, ""));
    let (integral, _) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let integral_digits = integral.bytes().filter(u8::is_ascii_digit).count() as i64;
    let digits = mantissa.bytes().filter(u8::is_ascii_digit);
    let zeros = digits.clone().take_while(|&byte| byte == b'0').count();
    let mut significant = digits.skip(zeros).peekable();
    if significant.peek().is_none() {
        return (i64::MIN, significant);
    }
    let negative = exponent.starts_with('-');
    let exponent = exponent
        .bytes()
        .filter(u8::is_ascii_digit)
        .fold(0i64, |value, digit| {
            value
                .saturating_mul(10)
                .saturating_add(i64::from(digit - b'0'))
        });
    let order = (integral_digits - zeros as i64).saturating_add(if negative {
        -exponent
    } else {
        exponent
    });
    (order, significant)
}

fn compare_decimals(left: &str, right: &str) -> Ordering {
    let (a, mut lhs) = significant_decimal(left);
    let (b, mut rhs) = significant_decimal(right);
    match a.cmp(&b) {
        Ordering::Equal => loop {
            let (left, right) = (lhs.next(), rhs.next());
            if left.is_none() && right.is_none() {
                return Ordering::Equal;
            }
            match left.unwrap_or(b'0').cmp(&right.unwrap_or(b'0')) {
                Ordering::Equal => {}
                order => return order,
            }
        },
        order => order,
    }
}
