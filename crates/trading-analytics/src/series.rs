use trading_domain::Decimal;

use crate::indicators::IndicatorError;

/// OHLCV candle timestamp is its UTC Unix-millisecond close time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OhlcvBar {
    pub timestamp_ms: i64,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
    pub volume: Decimal,
}

impl OhlcvBar {
    pub fn new(
        timestamp_ms: i64,
        open: Decimal,
        high: Decimal,
        low: Decimal,
        close: Decimal,
        volume: Decimal,
    ) -> Result<Self, IndicatorError> {
        let bar = Self {
            timestamp_ms,
            open,
            high,
            low,
            close,
            volume,
        };
        validate_bars(std::slice::from_ref(&bar))?;
        Ok(bar)
    }
}

pub fn validate_bars(bars: &[OhlcvBar]) -> Result<(), IndicatorError> {
    if bars.is_empty() {
        return Err(IndicatorError::InsufficientData);
    }
    for (index, bar) in bars.iter().enumerate() {
        if bar.timestamp_ms < 0
            || !bar.open.is_positive()
            || !bar.high.is_positive()
            || !bar.low.is_positive()
            || !bar.close.is_positive()
            || !bar.volume.is_non_negative()
        {
            return Err(IndicatorError::InvalidBar);
        }
        let high_open = compare(bar.high, bar.open)?;
        let high_close = compare(bar.high, bar.close)?;
        let high_low = compare(bar.high, bar.low)?;
        let low_open = compare(bar.low, bar.open)?;
        let low_close = compare(bar.low, bar.close)?;
        if high_open.is_lt()
            || high_close.is_lt()
            || high_low.is_lt()
            || low_open.is_gt()
            || low_close.is_gt()
        {
            return Err(IndicatorError::InvalidBar);
        }
        if index > 0 && bars[index - 1].timestamp_ms >= bar.timestamp_ms {
            return Err(IndicatorError::NonIncreasingTimestamp);
        }
    }
    Ok(())
}

fn compare(a: Decimal, b: Decimal) -> Result<std::cmp::Ordering, IndicatorError> {
    a.checked_cmp(b).ok_or(IndicatorError::ArithmeticOverflow)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::{OhlcvBar, validate_bars};
    use trading_domain::Decimal;
    fn d(value: i128) -> Decimal {
        Decimal::new(value, 0).expect("fixture")
    }

    #[test]
    fn validates_ohlc_geometry_and_time_order() {
        let a = OhlcvBar::new(1, d(100), d(105), d(95), d(101), d(10)).expect("valid");
        let b = OhlcvBar::new(2, d(101), d(106), d(99), d(104), d(12)).expect("valid");
        assert!(validate_bars(&[a, b]).is_ok());
        assert!(validate_bars(&[b, a]).is_err());
    }

    #[test]
    fn rejects_bad_range_and_negative_volume() {
        assert!(OhlcvBar::new(1, d(100), d(99), d(95), d(101), d(1)).is_err());
        assert!(OhlcvBar::new(1, d(100), d(105), d(95), d(101), d(-1)).is_err());
    }
}
