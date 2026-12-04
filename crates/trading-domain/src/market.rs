use crate::Decimal;

/// Exchange identity. The initial product deliberately supports Kraken only.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Venue {
    Kraken,
}

/// Canonical spot instrument identity.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct InstrumentId {
    venue: Venue,
    symbol: String,
    base: String,
    quote: String,
}

impl InstrumentId {
    pub fn new(
        venue: Venue,
        symbol: impl Into<String>,
        base: impl Into<String>,
        quote: impl Into<String>,
    ) -> Result<Self, InstrumentError> {
        let symbol = symbol.into();
        let base = base.into();
        let quote = quote.into();

        if !is_valid_code(&symbol) || !is_valid_code(&base) || !is_valid_code(&quote) {
            return Err(InstrumentError::InvalidCode);
        }

        Ok(Self {
            venue,
            symbol,
            base,
            quote,
        })
    }

    pub const fn venue(&self) -> Venue {
        self.venue
    }

    pub fn symbol(&self) -> &str {
        &self.symbol
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn quote(&self) -> &str {
        &self.quote
    }
}

fn is_valid_code(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 32
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || byte == b'/' || byte == b'-' || byte == b'_'
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstrumentError {
    InvalidCode,
}

/// Quality classification attached to a market snapshot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DataQuality {
    Valid,
    Stale,
    Incomplete,
    Invalid,
}

/// Immutable, timestamped market observation.
///
/// Values are decimal and source provenance is represented by snapshot_id.
/// This contract does not claim that the observation is current or tradable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MarketSnapshot {
    pub snapshot_id: String,
    pub instrument: InstrumentId,
    pub observed_at_ms: i64,
    pub received_at_ms: i64,
    pub bid: Option<Decimal>,
    pub ask: Option<Decimal>,
    pub last: Option<Decimal>,
    pub base_volume_24h: Option<Decimal>,
    pub quality: DataQuality,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarketSnapshotError {
    EmptySnapshotId,
    InvalidTimestamp,
    NegativePriceOrVolume,
    CrossedBook,
    PriceComparisonOverflow,
}

impl MarketSnapshot {
    pub fn validate(&self) -> Result<(), MarketSnapshotError> {
        if self.snapshot_id.trim().is_empty() {
            return Err(MarketSnapshotError::EmptySnapshotId);
        }
        if self.observed_at_ms < 0
            || self.received_at_ms < 0
            || self.received_at_ms < self.observed_at_ms
        {
            return Err(MarketSnapshotError::InvalidTimestamp);
        }

        for value in [self.bid, self.ask, self.last, self.base_volume_24h]
            .into_iter()
            .flatten()
        {
            if !value.is_non_negative() {
                return Err(MarketSnapshotError::NegativePriceOrVolume);
            }
        }

        if let (Some(bid), Some(ask)) = (self.bid, self.ask) {
            let ordering = bid
                .checked_cmp(ask)
                .ok_or(MarketSnapshotError::PriceComparisonOverflow)?;
            if ordering.is_gt() {
                return Err(MarketSnapshotError::CrossedBook);
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{DataQuality, InstrumentId, MarketSnapshot, MarketSnapshotError, Venue};
    use crate::Decimal;

    fn instrument() -> InstrumentId {
        InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD").expect("valid instrument")
    }

    #[test]
    fn rejects_whitespace_in_instrument_codes() {
        assert!(InstrumentId::new(Venue::Kraken, "BTC /USD", "BTC", "USD").is_err());
    }

    #[test]
    fn validates_market_snapshot_timestamps() {
        let snapshot = MarketSnapshot {
            snapshot_id: "snapshot-1".to_owned(),
            instrument: instrument(),
            observed_at_ms: 20,
            received_at_ms: 10,
            bid: Some(Decimal::new(100, 0).expect("valid decimal")),
            ask: Some(Decimal::new(101, 0).expect("valid decimal")),
            last: None,
            base_volume_24h: None,
            quality: DataQuality::Valid,
        };
        assert_eq!(
            snapshot.validate(),
            Err(MarketSnapshotError::InvalidTimestamp)
        );
    }

    #[test]
    fn rejects_crossed_order_book() {
        let snapshot = MarketSnapshot {
            snapshot_id: "snapshot-2".to_owned(),
            instrument: instrument(),
            observed_at_ms: 10,
            received_at_ms: 20,
            bid: Some(Decimal::new(102, 0).expect("valid decimal")),
            ask: Some(Decimal::new(101, 0).expect("valid decimal")),
            last: None,
            base_volume_24h: None,
            quality: DataQuality::Valid,
        };
        assert_eq!(snapshot.validate(), Err(MarketSnapshotError::CrossedBook));
    }
}
