#![forbid(unsafe_code)]

//! Pure deterministic exact-decimal market analytics.

mod indicators;
mod series;

pub use indicators::{
    IndicatorError, IndicatorPoint, MacdPoint, BollingerPoint,
    average_true_range, bollinger_bands, exponential_moving_average,
    macd, relative_strength_index, rolling_volatility,
    simple_moving_average, volume_weighted_average_price,
};
pub use series::{OhlcvBar, validate_bars};

pub const ANALYTICS_SCALE: u32 = 12;
