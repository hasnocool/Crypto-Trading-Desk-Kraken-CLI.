use std::cmp::Ordering;
use std::fmt;

/// Exact base-10 decimal represented by an integer coefficient and scale.
///
/// For example, coefficient 12345 with scale 2 represents 123.45.
/// This type deliberately avoids binary floating-point for financial values.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Decimal {
    coefficient: i128,
    scale: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DecimalError {
    ScaleOutOfRange,
}

impl Decimal {
    pub const MAX_SCALE: u32 = 18;

    pub const fn new(coefficient: i128, scale: u32) -> Result<Self, DecimalError> {
        if scale > Self::MAX_SCALE {
            return Err(DecimalError::ScaleOutOfRange);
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
        let (left, right, scale) = Self::aligned_coefficients(self, other)?;
        Some(Self {
            coefficient: left.checked_add(right)?,
            scale,
        })
    }

    pub fn checked_sub(self, other: Self) -> Option<Self> {
        let (left, right, scale) = Self::aligned_coefficients(self, other)?;
        Some(Self {
            coefficient: left.checked_sub(right)?,
            scale,
        })
    }

    pub fn checked_cmp(self, other: Self) -> Option<Ordering> {
        let (left, right, _) = Self::aligned_coefficients(self, other)?;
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

impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}e-{}", self.coefficient, self.scale)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{Decimal, DecimalError};
    use std::cmp::Ordering;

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
        let sum = left.checked_add(right).expect("no overflow");
        assert_eq!(sum.coefficient(), 130);
        assert_eq!(sum.scale(), 2);
    }

    #[test]
    fn rejects_scale_above_supported_precision() {
        assert_eq!(
            Decimal::new(1, Decimal::MAX_SCALE + 1),
            Err(DecimalError::ScaleOutOfRange)
        );
    }

    #[test]
    fn reports_overflow_instead_of_wrapping() {
        let huge = Decimal::new(i128::MAX, 0).expect("valid scale");
        let small_fraction = Decimal::new(1, 1).expect("valid scale");
        assert_eq!(huge.checked_cmp(small_fraction), None);
    }
}
