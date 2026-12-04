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

impl std::fmt::Display for DecimalError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ScaleOutOfRange => formatter.write_str("decimal scale out of range"),
            Self::InvalidSyntax => formatter.write_str("decimal syntax was invalid"),
            Self::Overflow => formatter.write_str("decimal operation overflowed"),
        }
    }
}

impl std::error::Error for DecimalError {}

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
        Self {
            coefficient: 0,
            scale: 0,
        }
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
    pub fn checked_abs(self) -> Option<Self> {
        Self::new(self.coefficient.checked_abs()?, self.scale).ok()
    }

    /// Multiply and round at the requested scale using half-away-from-zero.
    pub fn checked_mul_to_scale(self, other: Self, output_scale: u32) -> Option<Self> {
        if output_scale > Self::MAX_SCALE {
            return None;
        }
        let coefficient = self.coefficient.checked_mul(other.coefficient)?;
        let product_scale = self.scale.checked_add(other.scale)?;
        let coefficient = if product_scale > output_scale {
            Self::round_div_half_away_from_zero(
                coefficient,
                Self::power_of_ten(product_scale - output_scale)?,
            )?
        } else {
            coefficient.checked_mul(Self::power_of_ten(output_scale - product_scale)?)?
        };
        Self::new(coefficient, output_scale).ok()
    }

    /// Divide and round at the requested scale using half-away-from-zero.
    pub fn checked_div_to_scale(self, other: Self, output_scale: u32) -> Option<Self> {
        if output_scale > Self::MAX_SCALE || other.coefficient == 0 {
            return None;
        }
        let exponent = i64::from(other.scale)
            .checked_add(i64::from(output_scale))?
            .checked_sub(i64::from(self.scale))?;
        let (numerator, denominator) = if exponent >= 0 {
            (
                self.coefficient
                    .checked_mul(Self::power_of_ten(u32::try_from(exponent).ok()?)?)?,
                other.coefficient,
            )
        } else {
            (
                self.coefficient,
                other.coefficient.checked_mul(Self::power_of_ten(
                    u32::try_from(exponent.checked_neg()?).ok()?,
                )?)?,
            )
        };
        Self::new(
            Self::round_div_half_away_from_zero(numerator, denominator)?,
            output_scale,
        )
        .ok()
    }

    /// Square root rounded to the nearest output unit; negative inputs fail.
    pub fn checked_sqrt_to_scale(self, output_scale: u32) -> Option<Self> {
        if self.coefficient < 0 || output_scale > Self::MAX_SCALE {
            return None;
        }
        if self.coefficient == 0 {
            return Some(Self::zero());
        }

        let exponent = i64::from(output_scale)
            .checked_mul(2)?
            .checked_sub(i64::from(self.scale))?;
        let (numerator, denominator) = if exponent >= 0 {
            (
                u128::try_from(self.coefficient).ok()?.checked_mul(
                    u128::try_from(Self::power_of_ten(u32::try_from(exponent).ok()?)?).ok()?,
                )?,
                1_u128,
            )
        } else {
            (
                u128::try_from(self.coefficient).ok()?,
                u128::try_from(Self::power_of_ten(
                    u32::try_from(exponent.checked_neg()?).ok()?,
                )?)
                .ok()?,
            )
        };

        let radicand = numerator / denominator;
        let root = Self::integer_sqrt(radicand);
        let lower_square = root.checked_mul(root)?;
        let midpoint_floor = lower_square.checked_add(root)?;
        let remainder = numerator % denominator;
        let quarter = denominator / 4 + u128::from(denominator % 4 != 0);
        let round_up =
            radicand > midpoint_floor || (radicand == midpoint_floor && remainder >= quarter);
        let rounded = if round_up { root.checked_add(1)? } else { root };
        Self::new(i128::try_from(rounded).ok()?, output_scale).ok()
    }

    fn round_div_half_away_from_zero(numerator: i128, denominator: i128) -> Option<i128> {
        if denominator == 0 {
            return None;
        }
        let quotient = numerator.checked_div(denominator)?;
        let remainder = numerator.checked_rem(denominator)?;
        if remainder == 0 {
            return Some(quotient);
        }
        let remainder_abs = remainder.unsigned_abs();
        let denominator_abs = denominator.unsigned_abs();
        if remainder_abs < denominator_abs - remainder_abs {
            return Some(quotient);
        }
        let negative = (numerator < 0) ^ (denominator < 0);
        quotient.checked_add(if negative { -1 } else { 1 })
    }

    fn integer_sqrt(value: u128) -> u128 {
        if value < 2 {
            return value;
        }
        let mut current = value;
        let mut next = current / 2;
        while next < current {
            current = next;
            next = (current + value / current) / 2;
        }
        current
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

        // JSON floating-point tokens may be serialized in exponent notation.
        // Parse the exponent as an integer and adjust coefficient/scale directly;
        // never convert through f32/f64.
        let (mantissa, exponent) = match text.find(['e', 'E']) {
            Some(index) => {
                let exponent = text[index + 1..]
                    .parse::<i64>()
                    .map_err(|_| DecimalError::InvalidSyntax)?;
                (&text[..index], exponent)
            }
            None => (text, 0),
        };

        let (negative, unsigned) = match mantissa.strip_prefix('-') {
            Some(value) => (true, value),
            None => (false, mantissa.strip_prefix('+').unwrap_or(mantissa)),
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

        let fractional_len =
            i64::try_from(fractional.len()).map_err(|_| DecimalError::ScaleOutOfRange)?;
        let mut scale = fractional_len
            .checked_sub(exponent)
            .ok_or(DecimalError::ScaleOutOfRange)?;

        let mut digits = String::with_capacity(whole.len() + fractional.len() + 1);
        if negative {
            digits.push('-');
        }
        digits.push_str(whole);
        digits.push_str(fractional);
        let mut coefficient = digits.parse::<i128>().map_err(|_| DecimalError::Overflow)?;

        if scale < 0 {
            let power = u32::try_from(-scale).map_err(|_| DecimalError::Overflow)?;
            let factor = Self::power_of_ten(power).ok_or(DecimalError::Overflow)?;
            coefficient = coefficient
                .checked_mul(factor)
                .ok_or(DecimalError::Overflow)?;
            scale = 0;
        }

        // Normalize trailing fractional zeros before enforcing storage precision.
        while scale > 0 && coefficient % 10 == 0 {
            coefficient /= 10;
            scale -= 1;
        }

        let scale = u32::try_from(scale).map_err(|_| DecimalError::ScaleOutOfRange)?;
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
        assert_eq!(
            Decimal::from_str("123.4500").expect("valid"),
            Decimal::from_str("123.45").expect("valid")
        );
        assert_eq!(
            Decimal::from_str("-0.007").expect("valid").to_string(),
            "-0.007"
        );
        assert_eq!(
            Decimal::from_str("0.00000000").expect("valid").to_string(),
            "0"
        );
    }

    #[test]
    fn formats_decimal_values_without_float_conversion() {
        assert_eq!(
            Decimal::new(12345, 2).expect("valid scale").to_string(),
            "123.45"
        );
        assert_eq!(
            Decimal::new(-7, 3).expect("valid scale").to_string(),
            "-0.007"
        );
        assert_eq!(Decimal::new(0, 8).expect("valid scale").to_string(), "0");
    }

    #[test]
    fn parses_json_exponent_notation_without_float_conversion() {
        assert_eq!(
            Decimal::from_str("1e-8").expect("valid").to_string(),
            "0.00000001"
        );
        assert_eq!(
            Decimal::from_str("1.25E+2").expect("valid").to_string(),
            "125"
        );
        assert_eq!(
            Decimal::from_str("1.2300e-3").expect("valid").to_string(),
            "0.00123"
        );
        assert_eq!(
            Decimal::from_str("-2.5e1").expect("valid").to_string(),
            "-25"
        );
    }

    #[test]
    fn rejects_invalid_exponents_and_characters() {
        assert_eq!(
            Decimal::from_str("1e-19"),
            Err(DecimalError::ScaleOutOfRange)
        );
        assert_eq!(Decimal::from_str("1.2e+"), Err(DecimalError::InvalidSyntax));
        assert_eq!(Decimal::from_str("1.2.3"), Err(DecimalError::InvalidSyntax));
        assert_eq!(Decimal::from_str("abc"), Err(DecimalError::InvalidSyntax));
    }

    #[test]
    fn rejects_scale_above_supported_precision() {
        assert_eq!(
            Decimal::from_str("0.0000000000000000001"),
            Err(DecimalError::ScaleOutOfRange)
        );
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
        assert_eq!(
            left.checked_add(right).expect("no overflow").to_string(),
            "1.3"
        );
    }
    #[test]
    fn checked_mul_div_and_sqrt_are_exact_to_requested_scale() {
        assert_eq!(
            Decimal::from_str("1.2345")
                .expect("a")
                .checked_mul_to_scale(Decimal::from_str("2.5").expect("b"), 8)
                .expect("product")
                .to_string(),
            "3.08625"
        );
        assert_eq!(
            Decimal::new(1, 0)
                .expect("one")
                .checked_div_to_scale(Decimal::new(3, 0).expect("three"), 6)
                .expect("third")
                .to_string(),
            "0.333333"
        );
        assert_eq!(
            Decimal::new(2, 0)
                .expect("two")
                .checked_sqrt_to_scale(6)
                .expect("root")
                .to_string(),
            "1.414214"
        );
    }

    #[test]
    fn checked_arithmetic_rejects_zero_division_and_negative_sqrt() {
        assert!(
            Decimal::new(1, 0)
                .expect("one")
                .checked_div_to_scale(Decimal::zero(), 8)
                .is_none()
        );
        assert!(
            Decimal::new(-1, 0)
                .expect("negative")
                .checked_sqrt_to_scale(6)
                .is_none()
        );
    }

    /// Deterministic seeded generator for reproducible property checks.
    struct Lcg(u64);

    impl Lcg {
        fn next_u64(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 11
        }

        fn decimal(&mut self) -> Decimal {
            let coefficient = i128::from(self.next_u64() % 1_000_000) - 500_000;
            let scale = u32::try_from(self.next_u64() % 7).expect("bound");
            Decimal::new(coefficient, scale).expect("fixture")
        }
    }

    #[test]
    fn seeded_decimal_properties_hold_across_generated_values() {
        let mut rng = Lcg(0x5eed_1234);
        for _ in 0..2_000 {
            let a = rng.decimal();
            let b = rng.decimal();

            // Addition is commutative and associative.
            let sum = a.checked_add(b).expect("sum");
            assert_eq!(sum, b.checked_add(a).expect("commuted sum"));
            if let (Some(left), Some(right)) = (
                a.checked_add(b).and_then(|s| s.checked_add(sum)),
                b.checked_add(sum).and_then(|s| a.checked_add(s)),
            ) {
                assert_eq!(left, right);
            }

            // Trailing zeros are normalized away.
            let scaled = Decimal::new(a.coefficient() * 10, a.scale() + 1);
            if let Ok(scaled) = scaled {
                assert_eq!(scaled, a);
            }

            // Multiplication is commutative at a fixed output scale.
            if let (Some(ab), Some(ba)) =
                (a.checked_mul_to_scale(b, 12), b.checked_mul_to_scale(a, 12))
            {
                assert_eq!(ab, ba);
            }

            // Multiplication then division round-trips within one unit of
            // the 12-digit output scale.
            if let Some(round_trip) = a
                .checked_mul_to_scale(b, 12)
                .and_then(|product| product.checked_div_to_scale(b, 12))
            {
                let delta = round_trip
                    .checked_sub(a)
                    .or_else(|| a.checked_sub(round_trip))
                    .expect("delta");
                let tolerance = Decimal::new(1, 12).expect("tolerance");
                assert!(delta.checked_cmp(tolerance).expect("cmp").is_le());
            }

            // Display round-trips through FromStr.
            let rendered = a.to_string();
            let parsed: Decimal = rendered.parse().expect("parse back");
            assert_eq!(parsed, a);
        }
    }
}
