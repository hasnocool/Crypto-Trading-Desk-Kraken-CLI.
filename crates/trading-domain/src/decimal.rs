use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

/// Exact base-10 decimal represented by an integer coefficient and scale.
/// For example, coefficient 12345 with scale 2 represents 123.45.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Decimal {
    coefficient: i128,
    scale: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecimalError {
    ScaleOutOfRange,
    InvalidSyntax,
    Overflow,
}

impl Decimal {
    pub const MAX_SCALE: u32 = 18;

    pub const fn new(mut coefficient: i128, mut scale: u32) -> Result<Self, DecimalError> {
        if scale > Self::MAX_SCALE {
            return Err(DecimalError::ScaleOutOfRange);
        }
        while scale > 0 && coefficient % 10 == 0 {
            coefficient /= 10;
            scale -= 1;
        }
        Ok(Self { coefficient, scale })
    }

    pub const fn zero() -> Self {
        Self { coefficient: 0, scale: 0 }
    }

    pub const fn coefficient(self) -> i128 {
        self.coefficient
    }

    pub const fn scale(self) -> u32 {
        self.scale
    }

    pub const fn is_positive(self) -> bool {
        self.coefficient > 0
    }

    pub const fn is_non_negative(self) -> bool {
        self.coefficient >= 0
    }

    pub fn checked_add(self, other: Self) -> Option<Self> {
        let (left, right, scale) = self.aligned_coefficients(other)?;
        Self::new(left.checked_add(right)?, scale).ok()
    }

    pub fn checked_sub(self, other: Self) -> Option<Self> {
        let (left, right, scale) = self.aligned_coefficients(other)?;
        Self::new(left.checked_sub(right)?, scale).ok()
    }

    pub fn checked_cmp(self, other: Self) -> Option<Ordering> {
        let (left, right, _) = self.aligned_coefficients(other)?;
        Some(left.cmp(&right))
    }

    fn aligned_coefficients(self, other: Self) -> Option<(i128, i128, u32)> {
        let scale = self.scale.max(other.scale);
        let left_factor = Self::power_of_ten(scale.checked_sub(self.scale)?)?;
        let right_factor = Self::power_of_ten(scale.checked_sub(other.scale)?)?;
        Some((
            self.coefficient.checked_mul(left_factor)?,
            other.coefficient.checked_mul(right_factor)?,
            scale,
        ))
    }

    fn power_of_ten(power: u32) -> Option<i128> {
        let mut value = 1_i128;
        for _ in 0..power {
            value = value.checked_mul(10)?;
        }
        Some(value)
    }
}

impl FromStr for Decimal {
    type Err = DecimalError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let text = input.trim();
        if text.is_empty() {
            return Err(DecimalError::InvalidSyntax);
        }

        let (negative, unsigned) = match text.strip_prefix('-') {
            Some(value) => (true, value),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let mut parts = unsigned.split('.');
        let whole = parts.next().ok_or(DecimalError::InvalidSyntax)?;
        let fractional = parts.next().unwrap_or("");
        if parts.next().is_some()
            || whole.is_empty()
            || !whole.bytes().all(|byte| byte.is_ascii_digit())
            || !fractional.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(DecimalError::InvalidSyntax);
        }

        let scale = u32::try_from(fractional.len()).map_err(|_| DecimalError::ScaleOutOfRange)?;
        if scale > Self::MAX_SCALE {
            return Err(DecimalError::ScaleOutOfRange);
        }

        let mut digits = String::with_capacity(whole.len() + fractional.len() + 1);
        if negative {
            digits.push('-');
        }
        digits.push_str(whole);
        digits.push_str(fractional);
        let coefficient = digits.parse::<i128>().map_err(|_| DecimalError::Overflow)?;
        Self::new(coefficient, scale)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = self.coefficient.to_string();
        let is_negative = value.starts_with('-');
        let digits = value.strip_prefix('-').unwrap_or(&value);
        let scale = usize::try_from(self.scale).map_err(|_| fmt::Error)?;
        if scale == 0 {
            return formatter.write_str(&value);
        }
        if is_negative {
            formatter.write_str("-")?;
        }
        if digits.len() <= scale {
            formatter.write_str("0.")?;
            for _ in 0..(scale - digits.len()) {
                formatter.write_str("0")?;
            }
            formatter.write_str(digits)
        } else {
            let split = digits.len() - scale;
            formatter.write_str(&digits[..split])?;
            formatter.write_str(".")?;
            formatter.write_str(&digits[split..])
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{Decimal, DecimalError};
    use std::cmp::Ordering;
    use std::str::FromStr;

    #[test]
    fn parses_and_formats_exact_decimal_strings() {
        assert_eq!(Decimal::from_str("123.4500").expect("valid"), Decimal::from_str("123.45").expect("valid"));
        assert_eq!(Decimal::from_str("-0.007").expect("valid").to_string(), "-0.007");
        assert_eq!(Decimal::from_str("0.00000000").expect("valid").to_string(), "0");
    }

    #[test]
    fn rejects_exponents_and_invalid_characters() {
        assert_eq!(Decimal::from_str("1e-8"), Err(DecimalError::InvalidSyntax));
        assert_eq!(Decimal::from_str("1.2.3"), Err(DecimalError::InvalidSyntax));
        assert_eq!(Decimal::from_str("abc"), Err(DecimalError::InvalidSyntax));
    }

    #[test]
    fn rejects_scale_above_supported_precision() {
        assert_eq!(Decimal::from_str("0.0000000000000000001"), Err(DecimalError::ScaleOutOfRange));
    }

    #[test]
    fn compares_values_with_different_scales() {
        let one = Decimal::new(100, 2).expect("valid scale");
        let same_one = Decimal::new(1, 0).expect("valid scale");
        assert_eq!(one.checked_cmp(same_one), Some(Ordering::Equal));
    }

    #[test]
    fn adds_values_without_binary_float_rounding() {
        let left = Decimal::new(123, 2).expect("valid scale");
        let right = Decimal::new(7, 2).expect("valid scale");
        assert_eq!(left.checked_add(right).expect("no overflow").to_string(), "1.3");
    }
}
