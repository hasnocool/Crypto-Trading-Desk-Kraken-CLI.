use crate::ANALYTICS_SCALE;
use crate::series::{OhlcvBar, validate_bars};
use std::cmp::Ordering;
use trading_domain::Decimal;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndicatorError {
    InvalidPeriod,
    InsufficientData,
    InvalidBar,
    NonIncreasingTimestamp,
    InvalidMultiplier,
    ZeroVolumeWindow,
    ArithmeticOverflow,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IndicatorPoint {
    pub timestamp_ms: i64,
    pub value: Decimal,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MacdPoint {
    pub timestamp_ms: i64,
    pub macd: Decimal,
    pub signal: Decimal,
    pub histogram: Decimal,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BollingerPoint {
    pub timestamp_ms: i64,
    pub middle: Decimal,
    pub upper: Decimal,
    pub lower: Decimal,
}

fn zero() -> Decimal {
    Decimal::zero()
}
fn integer(n: usize) -> Result<Decimal, IndicatorError> {
    Decimal::new(
        i128::try_from(n).map_err(|_| IndicatorError::ArithmeticOverflow)?,
        0,
    )
    .map_err(|_| IndicatorError::ArithmeticOverflow)
}
fn add(a: Decimal, b: Decimal) -> Result<Decimal, IndicatorError> {
    a.checked_add(b).ok_or(IndicatorError::ArithmeticOverflow)
}
fn sub(a: Decimal, b: Decimal) -> Result<Decimal, IndicatorError> {
    a.checked_sub(b).ok_or(IndicatorError::ArithmeticOverflow)
}
fn mul(a: Decimal, b: Decimal) -> Result<Decimal, IndicatorError> {
    a.checked_mul_to_scale(b, ANALYTICS_SCALE)
        .ok_or(IndicatorError::ArithmeticOverflow)
}
fn div(a: Decimal, b: Decimal) -> Result<Decimal, IndicatorError> {
    a.checked_div_to_scale(b, ANALYTICS_SCALE)
        .ok_or(IndicatorError::ArithmeticOverflow)
}
fn cmp(a: Decimal, b: Decimal) -> Result<Ordering, IndicatorError> {
    a.checked_cmp(b).ok_or(IndicatorError::ArithmeticOverflow)
}
fn mean(values: &[Decimal]) -> Result<Decimal, IndicatorError> {
    if values.is_empty() {
        return Err(IndicatorError::InvalidPeriod);
    }
    let sum = values.iter().try_fold(zero(), |sum, v| add(sum, *v))?;
    div(sum, integer(values.len())?)
}
fn validate_period(bars: &[OhlcvBar], period: usize) -> Result<(), IndicatorError> {
    validate_bars(bars)?;
    if period == 0 {
        return Err(IndicatorError::InvalidPeriod);
    }
    if bars.len() < period {
        return Err(IndicatorError::InsufficientData);
    }
    Ok(())
}
fn closes(bars: &[OhlcvBar]) -> Vec<Decimal> {
    bars.iter().map(|b| b.close).collect()
}

fn ema_values(values: &[Decimal], period: usize) -> Result<Vec<Option<Decimal>>, IndicatorError> {
    if period == 0 {
        return Err(IndicatorError::InvalidPeriod);
    }
    if values.len() < period {
        return Err(IndicatorError::InsufficientData);
    }
    let mut result = vec![None; values.len()];
    let mut previous = mean(&values[..period])?;
    result[period - 1] = Some(previous);
    let alpha = div(
        Decimal::new(2, 0).map_err(|_| IndicatorError::ArithmeticOverflow)?,
        integer(
            period
                .checked_add(1)
                .ok_or(IndicatorError::ArithmeticOverflow)?,
        )?,
    )?;
    for index in period..values.len() {
        previous = add(previous, mul(sub(values[index], previous)?, alpha)?)?;
        result[index] = Some(previous);
    }
    Ok(result)
}
fn population_std_dev(values: &[Decimal]) -> Result<Decimal, IndicatorError> {
    if values.is_empty() {
        return Err(IndicatorError::InvalidPeriod);
    }
    let average = mean(values)?;
    let squares = values.iter().try_fold(zero(), |sum, value| {
        let diff = sub(*value, average)?;
        add(sum, mul(diff, diff)?)
    })?;
    div(squares, integer(values.len())?)?
        .checked_sqrt_to_scale(ANALYTICS_SCALE)
        .ok_or(IndicatorError::ArithmeticOverflow)
}
fn tr(bar: &OhlcvBar, previous_close: Option<Decimal>) -> Result<Decimal, IndicatorError> {
    let hl = sub(bar.high, bar.low)?;
    let Some(previous) = previous_close else {
        return Ok(hl);
    };
    let hc = bar
        .high
        .checked_sub(previous)
        .and_then(Decimal::checked_abs)
        .ok_or(IndicatorError::ArithmeticOverflow)?;
    let lc = bar
        .low
        .checked_sub(previous)
        .and_then(Decimal::checked_abs)
        .ok_or(IndicatorError::ArithmeticOverflow)?;
    let first = if cmp(hl, hc)?.is_gt() { hl } else { hc };
    Ok(if cmp(first, lc)?.is_gt() { first } else { lc })
}

pub fn simple_moving_average(
    bars: &[OhlcvBar],
    period: usize,
) -> Result<Vec<IndicatorPoint>, IndicatorError> {
    validate_period(bars, period)?;
    let mut sum = zero();
    let mut output = Vec::with_capacity(bars.len() - period + 1);
    for (i, bar) in bars.iter().enumerate() {
        sum = add(sum, bar.close)?;
        if i >= period {
            sum = sub(sum, bars[i - period].close)?;
        }
        if i + 1 >= period {
            output.push(IndicatorPoint {
                timestamp_ms: bar.timestamp_ms,
                value: div(sum, integer(period)?)?,
            });
        }
    }
    Ok(output)
}

/// EMA seeded from the first-period simple moving average.
pub fn exponential_moving_average(
    bars: &[OhlcvBar],
    period: usize,
) -> Result<Vec<IndicatorPoint>, IndicatorError> {
    validate_period(bars, period)?;
    Ok(ema_values(&closes(bars), period)?
        .into_iter()
        .enumerate()
        .filter_map(|(i, value)| {
            value.map(|value| IndicatorPoint {
                timestamp_ms: bars[i].timestamp_ms,
                value,
            })
        })
        .collect())
}

/// Wilder RSI; flat windows return 50 and gain-only windows return 100.
pub fn relative_strength_index(
    bars: &[OhlcvBar],
    period: usize,
) -> Result<Vec<IndicatorPoint>, IndicatorError> {
    validate_bars(bars)?;
    if period == 0 {
        return Err(IndicatorError::InvalidPeriod);
    }
    if bars.len() <= period {
        return Err(IndicatorError::InsufficientData);
    }
    let mut gains = Vec::with_capacity(bars.len() - 1);
    let mut losses = Vec::with_capacity(bars.len() - 1);
    for pair in bars.windows(2) {
        let change = sub(pair[1].close, pair[0].close)?;
        if change.is_positive() {
            gains.push(change);
            losses.push(zero());
        } else {
            gains.push(zero());
            losses.push(
                change
                    .checked_abs()
                    .ok_or(IndicatorError::ArithmeticOverflow)?,
            );
        }
    }
    let divisor = integer(period)?;
    let mut avg_gain = div(
        gains[..period].iter().try_fold(zero(), |s, x| add(s, *x))?,
        divisor,
    )?;
    let mut avg_loss = div(
        losses[..period]
            .iter()
            .try_fold(zero(), |s, x| add(s, *x))?,
        divisor,
    )?;
    let hundred = Decimal::new(100, 0).map_err(|_| IndicatorError::ArithmeticOverflow)?;
    let fifty = Decimal::new(50, 0).map_err(|_| IndicatorError::ArithmeticOverflow)?;
    let one = Decimal::new(1, 0).map_err(|_| IndicatorError::ArithmeticOverflow)?;
    let mut output = Vec::with_capacity(bars.len() - period);
    for i in period..bars.len() {
        if i > period {
            avg_gain = div(
                add(mul(avg_gain, integer(period - 1)?)?, gains[i - 1])?,
                divisor,
            )?;
            avg_loss = div(
                add(mul(avg_loss, integer(period - 1)?)?, losses[i - 1])?,
                divisor,
            )?;
        }
        let value = if !avg_gain.is_positive() && !avg_loss.is_positive() {
            fifty
        } else if !avg_loss.is_positive() {
            hundred
        } else {
            sub(hundred, div(hundred, add(one, div(avg_gain, avg_loss)?)?)?)?
        };
        output.push(IndicatorPoint {
            timestamp_ms: bars[i].timestamp_ms,
            value,
        });
    }
    Ok(output)
}

pub fn macd(
    bars: &[OhlcvBar],
    fast_period: usize,
    slow_period: usize,
    signal_period: usize,
) -> Result<Vec<MacdPoint>, IndicatorError> {
    validate_bars(bars)?;
    if fast_period == 0 || slow_period == 0 || signal_period == 0 || fast_period >= slow_period {
        return Err(IndicatorError::InvalidPeriod);
    }
    let minimum = slow_period
        .checked_add(signal_period - 1)
        .ok_or(IndicatorError::ArithmeticOverflow)?;
    if bars.len() < minimum {
        return Err(IndicatorError::InsufficientData);
    }
    let values = closes(bars);
    let fast = ema_values(&values, fast_period)?;
    let slow = ema_values(&values, slow_period)?;
    let mut positions = Vec::new();
    let mut raw = Vec::new();
    for i in 0..bars.len() {
        if let (Some(f), Some(s)) = (fast[i], slow[i]) {
            positions.push(i);
            raw.push(sub(f, s)?);
        }
    }
    let signal = ema_values(&raw, signal_period)?;
    let mut output = Vec::new();
    for (i, s) in signal.into_iter().enumerate() {
        if let Some(signal_value) = s {
            let bar_index = positions[i];
            let macd_value = raw[i];
            output.push(MacdPoint {
                timestamp_ms: bars[bar_index].timestamp_ms,
                macd: macd_value,
                signal: signal_value,
                histogram: sub(macd_value, signal_value)?,
            });
        }
    }
    Ok(output)
}

/// Wilder ATR seeded by the mean of the initial true-range window.
pub fn average_true_range(
    bars: &[OhlcvBar],
    period: usize,
) -> Result<Vec<IndicatorPoint>, IndicatorError> {
    validate_period(bars, period)?;
    let ranges = bars
        .iter()
        .enumerate()
        .map(|(i, bar)| tr(bar, i.checked_sub(1).map(|p| bars[p].close)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut previous = mean(&ranges[..period])?;
    let mut output = Vec::with_capacity(bars.len() - period + 1);
    output.push(IndicatorPoint {
        timestamp_ms: bars[period - 1].timestamp_ms,
        value: previous,
    });
    for i in period..bars.len() {
        previous = div(
            add(mul(previous, integer(period - 1)?)?, ranges[i])?,
            integer(period)?,
        )?;
        output.push(IndicatorPoint {
            timestamp_ms: bars[i].timestamp_ms,
            value: previous,
        });
    }
    Ok(output)
}

/// Rolling VWAP using typical price (high + low + close) / 3.
pub fn volume_weighted_average_price(
    bars: &[OhlcvBar],
    period: usize,
) -> Result<Vec<IndicatorPoint>, IndicatorError> {
    validate_period(bars, period)?;
    let three = Decimal::new(3, 0).map_err(|_| IndicatorError::ArithmeticOverflow)?;
    let typical = bars
        .iter()
        .map(|b| div(add(add(b.high, b.low)?, b.close)?, three))
        .collect::<Result<Vec<_>, _>>()?;
    let weighted = typical
        .iter()
        .zip(bars)
        .map(|(p, b)| mul(*p, b.volume))
        .collect::<Result<Vec<_>, _>>()?;
    let mut price_volume = zero();
    let mut volume = zero();
    let mut output = Vec::with_capacity(bars.len() - period + 1);
    for i in 0..bars.len() {
        price_volume = add(price_volume, weighted[i])?;
        volume = add(volume, bars[i].volume)?;
        if i >= period {
            price_volume = sub(price_volume, weighted[i - period])?;
            volume = sub(volume, bars[i - period].volume)?;
        }
        if i + 1 >= period {
            // A zero-volume window is valid input (validate_bars allows it):
            // VWAP is simply undefined for that window and yields no point
            // instead of failing the whole computation.
            if volume.is_positive() {
                output.push(IndicatorPoint {
                    timestamp_ms: bars[i].timestamp_ms,
                    value: div(price_volume, volume)?,
                });
            }
        }
    }
    Ok(output)
}

/// Population standard deviation of simple close-to-close returns; not annualized.
pub fn rolling_volatility(
    bars: &[OhlcvBar],
    period: usize,
) -> Result<Vec<IndicatorPoint>, IndicatorError> {
    validate_bars(bars)?;
    if period == 0 {
        return Err(IndicatorError::InvalidPeriod);
    }
    if bars.len() <= period {
        return Err(IndicatorError::InsufficientData);
    }
    let one = Decimal::new(1, 0).map_err(|_| IndicatorError::ArithmeticOverflow)?;
    let mut returns = Vec::with_capacity(bars.len() - 1);
    for pair in bars.windows(2) {
        returns.push(sub(
            div(sub(pair[1].close, pair[0].close)?, pair[0].close)?,
            one,
        )?);
    }
    let mut output = Vec::with_capacity(returns.len() - period + 1);
    for end in period..=returns.len() {
        output.push(IndicatorPoint {
            timestamp_ms: bars[end].timestamp_ms,
            value: population_std_dev(&returns[end - period..end])?,
        });
    }
    Ok(output)
}

pub fn bollinger_bands(
    bars: &[OhlcvBar],
    period: usize,
    multiplier: Decimal,
) -> Result<Vec<BollingerPoint>, IndicatorError> {
    validate_period(bars, period)?;
    if !multiplier.is_positive() {
        return Err(IndicatorError::InvalidMultiplier);
    }
    let values = closes(bars);
    let mut output = Vec::with_capacity(bars.len() - period + 1);
    for end in period..=bars.len() {
        let window = &values[end - period..end];
        let middle = mean(window)?;
        let width = mul(population_std_dev(window)?, multiplier)?;
        output.push(BollingerPoint {
            timestamp_ms: bars[end - 1].timestamp_ms,
            middle,
            upper: add(middle, width)?,
            lower: sub(middle, width)?,
        });
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::{
        average_true_range, bollinger_bands, exponential_moving_average, macd,
        relative_strength_index, rolling_volatility, simple_moving_average,
        volume_weighted_average_price,
    };
    use crate::OhlcvBar;
    use trading_domain::Decimal;
    fn d(n: i128) -> Decimal {
        Decimal::new(n, 0).expect("fixture")
    }
    fn bars(values: &[i128]) -> Vec<OhlcvBar> {
        values
            .iter()
            .enumerate()
            .map(|(i, value)| {
                let p = d(*value);
                OhlcvBar::new(
                    i64::try_from(i + 1).expect("time"),
                    p,
                    p.checked_add(d(1)).expect("high"),
                    p.checked_sub(d(1)).expect("low"),
                    p,
                    d(10),
                )
                .expect("bar")
            })
            .collect()
    }

    #[test]
    fn sma_ema_and_rsi_have_defined_seeds() {
        let input = bars(&[10, 11, 12, 13, 14, 15]);
        assert_eq!(
            simple_moving_average(&input, 3).expect("SMA")[0]
                .value
                .to_string(),
            "11"
        );
        assert_eq!(
            exponential_moving_average(&input, 3).expect("EMA")[0]
                .value
                .to_string(),
            "11"
        );
        assert_eq!(
            relative_strength_index(&input, 3).expect("RSI")[0]
                .value
                .to_string(),
            "100"
        );
        let flat = bars(&[10, 10, 10, 10, 10]);
        assert_eq!(
            relative_strength_index(&flat, 3).expect("flat RSI")[0]
                .value
                .to_string(),
            "50"
        );
    }

    #[test]
    fn macd_atr_bollinger_and_volatility_produce_timestamped_values() {
        let input = bars(&[10, 11, 12, 11, 13, 14, 13, 15, 16, 15, 17, 18, 17, 19]);
        assert!(!average_true_range(&input, 3).expect("ATR").is_empty());
        assert!(!macd(&input, 2, 4, 2).expect("MACD").is_empty());
        assert!(!bollinger_bands(&input, 4, d(2)).expect("bands").is_empty());
        assert!(!rolling_volatility(&input, 3).expect("vol").is_empty());
    }

    #[test]
    fn vwap_weights_by_volume() {
        let input = vec![
            OhlcvBar::new(1, d(10), d(12), d(8), d(10), d(1)).expect("bar"),
            OhlcvBar::new(2, d(20), d(22), d(18), d(20), d(3)).expect("bar"),
        ];
        assert_eq!(
            volume_weighted_average_price(&input, 2).expect("vwap")[0]
                .value
                .to_string(),
            "17.5"
        );
    }

    #[test]
    fn bad_periods_and_multiplier_fail_closed() {
        let input = bars(&[10, 11, 12]);
        assert!(simple_moving_average(&input, 0).is_err());
        assert!(simple_moving_average(&input, 4).is_err());
        assert!(bollinger_bands(&input, 2, d(-1)).is_err());
    }

    /// Deterministic, seeded generator so property checks are reproducible
    /// without adding a property-testing dependency.
    struct Lcg(u64);

    impl Lcg {
        fn next_u64(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 11
        }

        /// Positive decimal fixture in [1, 500] with two fractional digits.
        fn price(&mut self) -> Decimal {
            let units = i128::from(self.next_u64() % 50_000);
            Decimal::new(units, 2).expect("fixture scale")
        }

        fn volume(&mut self) -> Decimal {
            let units = i128::from(self.next_u64() % 1_000);
            Decimal::new(units, 0).expect("fixture scale")
        }
    }

    fn generated_bars(count: usize, seed: u64) -> Vec<OhlcvBar> {
        let mut rng = Lcg(seed);
        (0..count)
            .map(|index| {
                let close = rng.price();
                let open = rng.price();
                let base = min_decimal(open, close);
                let top = max_decimal(open, close);
                // The low stays positive: the subtraction only applies when
                // the generated spread fits under the bar's lower price.
                let spread = rng.price();
                let low = if base.checked_cmp(spread).expect("cmp").is_gt() {
                    base.checked_sub(spread).expect("low")
                } else {
                    base
                };
                let high = top.checked_add(spread).expect("high");
                OhlcvBar::new(
                    i64::try_from(index + 1).expect("time") * 60_000,
                    open,
                    high,
                    low,
                    close,
                    rng.volume(),
                )
                .expect("bar")
            })
            .collect()
    }

    fn max_decimal(a: Decimal, b: Decimal) -> Decimal {
        if a.checked_cmp(b).expect("cmp").is_ge() {
            a
        } else {
            b
        }
    }

    fn min_decimal(a: Decimal, b: Decimal) -> Decimal {
        if a.checked_cmp(b).expect("cmp").is_le() {
            a
        } else {
            b
        }
    }

    #[test]
    fn indicator_outputs_align_to_source_bar_timestamps() {
        let input = bars(&[10, 11, 12, 11, 13, 14, 13, 15, 16, 15, 17, 18, 17, 19]);
        let macd = macd(&input, 2, 4, 2).expect("macd");
        let volatility = rolling_volatility(&input, 3).expect("volatility");
        let bands = bollinger_bands(&input, 4, d(2)).expect("bands");

        // MACD is emitted from the signal-period seed bar onward, in order: the
        // MACD line starts at slow_period - 1 and the signal line adds a
        // further signal_period - 1 bars of delay.
        assert_eq!(macd[0].timestamp_ms, input[4].timestamp_ms);
        for (index, point) in macd.iter().enumerate() {
            assert_eq!(point.timestamp_ms, input[index + 4].timestamp_ms);
        }
        // Volatility maps its returns window to the bar where the last return
        // completes, so the first point lands on input[period].
        assert_eq!(volatility[0].timestamp_ms, input[3].timestamp_ms);
        for (index, point) in volatility.iter().enumerate() {
            assert_eq!(point.timestamp_ms, input[index + 3].timestamp_ms);
        }
        // Bollinger bands are attached to the last bar of each window.
        assert_eq!(bands[0].timestamp_ms, input[3].timestamp_ms);
        for (index, point) in bands.iter().enumerate() {
            assert_eq!(point.timestamp_ms, input[index + 3].timestamp_ms);
        }
    }

    #[test]
    fn vwap_skips_only_the_zero_volume_window() {
        let input = vec![
            OhlcvBar::new(60_000, d(10), d(12), d(8), d(10), d(0)).expect("bar"),
            OhlcvBar::new(120_000, d(11), d(13), d(9), d(11), d(0)).expect("bar"),
            OhlcvBar::new(180_000, d(12), d(14), d(10), d(12), d(4)).expect("bar"),
        ];
        let vwap = volume_weighted_average_price(&input, 2).expect("vwap");
        // The first window has zero total volume and yields no point; the
        // second window is well-formed and maps to its final source bar.
        assert_eq!(vwap.len(), 1);
        assert_eq!(vwap[0].timestamp_ms, 180_000);
    }

    #[test]
    fn seeded_property_checks_hold_across_generated_series() {
        for seed in 1..=8_u64 {
            let input = generated_bars(90, seed * 7919);
            let period = 10_usize;

            let sma = simple_moving_average(&input, period).expect("sma");
            let atr = average_true_range(&input, period).expect("atr");
            let vwap = volume_weighted_average_price(&input, period).expect("vwap");
            let rsi = relative_strength_index(&input, period).expect("rsi");

            assert_eq!(sma.len(), input.len() - period + 1);
            assert_eq!(atr.len(), input.len() - period + 1);
            assert_eq!(vwap.len(), input.len() - period + 1);
            for (index, point) in sma.iter().enumerate() {
                let window = &input[index..index + period];
                let mut window_low = window[0].low;
                let mut window_high = window[0].high;
                for bar in &window[1..] {
                    window_low = min_decimal(window_low, bar.low);
                    window_high = max_decimal(window_high, bar.high);
                }
                // A simple average of closes lies within the bar range.
                assert!(point.value.checked_cmp(window_low).expect("cmp").is_ge());
                assert!(point.value.checked_cmp(window_high).expect("cmp").is_le());
                assert_eq!(point.timestamp_ms, window[period - 1].timestamp_ms);
            }
            for point in &atr {
                assert!(point.value.is_non_negative());
            }
            for point in &vwap {
                assert!(point.value.is_positive());
            }
            for point in &rsi {
                assert!(point.value.is_non_negative());
            }
        }
    }
}
