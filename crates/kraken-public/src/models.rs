use trading_domain::{DataQuality, Decimal, InstrumentId, MarketSnapshot};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OhlcInterval {
    OneMinute,
    FiveMinutes,
    FifteenMinutes,
    ThirtyMinutes,
    OneHour,
    FourHours,
    OneDay,
    OneWeek,
    FifteenDays,
}

impl OhlcInterval {
    pub const fn minutes(self) -> u16 {
        match self {
            Self::OneMinute => 1,
            Self::FiveMinutes => 5,
            Self::FifteenMinutes => 15,
            Self::ThirtyMinutes => 30,
            Self::OneHour => 60,
            Self::FourHours => 240,
            Self::OneDay => 1_440,
            Self::OneWeek => 10_080,
            Self::FifteenDays => 21_600,
        }
    }
}

impl std::str::FromStr for OhlcInterval {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.parse::<u16>() {
            Ok(1) => Ok(Self::OneMinute),
            Ok(5) => Ok(Self::FiveMinutes),
            Ok(15) => Ok(Self::FifteenMinutes),
            Ok(30) => Ok(Self::ThirtyMinutes),
            Ok(60) => Ok(Self::OneHour),
            Ok(240) => Ok(Self::FourHours),
            Ok(1_440) => Ok(Self::OneDay),
            Ok(10_080) => Ok(Self::OneWeek),
            Ok(21_600) => Ok(Self::FifteenDays),
            _ => Err("unsupported Kraken OHLC interval in minutes"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetPair {
    pub pair_key: String,
    pub alt_name: Option<String>,
    /// AssetPairs.wsname is Kraken's WebSocket symbol alias; the v2 instrument channel provides current pair reference data.
    pub websocket_name: Option<String>,
    pub base_asset: String,
    pub quote_asset: String,
    pub price_decimals: Option<u32>,
    pub lot_decimals: Option<u32>,
    pub minimum_order_volume: Option<Decimal>,
    pub minimum_order_cost: Option<Decimal>,
    pub status: Option<String>,
}

/// A currently listed Kraken Spot pair as advertised by the public WebSocket v2
/// instrument channel. This is the authoritative v2 subscription symbol.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstrumentPair {
    pub symbol: String,
    pub base_asset: String,
    pub quote_asset: String,
    pub status: Option<String>,
    pub price_precision: Option<u32>,
    pub quantity_precision: Option<u32>,
    pub price_increment: Option<Decimal>,
    pub quantity_increment: Option<Decimal>,
    pub minimum_quantity: Option<Decimal>,
    pub minimum_cost: Option<Decimal>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Ticker {
    pub pair_key: String,
    pub ask: Decimal,
    pub bid: Decimal,
    pub last: Decimal,
    pub volume_today: Decimal,
    pub volume_24h: Decimal,
    pub high_24h: Decimal,
    pub low_24h: Decimal,
    pub open_today: Decimal,
    pub received_at_ms: i64,
}

impl Ticker {
    pub fn to_market_snapshot(
        &self,
        instrument: InstrumentId,
        snapshot_id: impl Into<String>,
    ) -> MarketSnapshot {
        MarketSnapshot {
            snapshot_id: snapshot_id.into(),
            instrument,
            observed_at_ms: self.received_at_ms,
            received_at_ms: self.received_at_ms,
            bid: Some(self.bid),
            ask: Some(self.ask),
            last: Some(self.last),
            base_volume_24h: Some(self.volume_24h),
            quality: DataQuality::Valid,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OhlcCandle {
    pub open_time_seconds: i64,
    pub open: Decimal,
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
    pub vwap: Decimal,
    pub volume: Decimal,
    pub trade_count: u64,
    /// Kraken's final OHLC row is the current, not-yet-finalized interval.
    pub is_current_interval: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OhlcSnapshot {
    pub pair_key: String,
    pub last_cursor: Option<String>,
    pub candles: Vec<OhlcCandle>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BookLevel {
    pub price: Decimal,
    pub quantity: Decimal,
    pub timestamp_seconds: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OrderBook {
    pub pair_key: String,
    pub bids: Vec<BookLevel>,
    pub asks: Vec<BookLevel>,
    pub received_at_ms: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TickerEventKind {
    Snapshot,
    Update,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TickerUpdate {
    pub symbol: String,
    /// Kraken-provided RFC3339 market-data timestamp when present.
    pub source_timestamp: Option<String>,
    pub event_kind: TickerEventKind,
    pub bid: Option<Decimal>,
    pub bid_quantity: Option<Decimal>,
    pub ask: Option<Decimal>,
    pub ask_quantity: Option<Decimal>,
    pub last: Option<Decimal>,
    pub volume_24h: Option<Decimal>,
    pub vwap_24h: Option<Decimal>,
    pub low_24h: Option<Decimal>,
    pub high_24h: Option<Decimal>,
    pub change_24h: Option<Decimal>,
    pub change_percent_24h: Option<Decimal>,
    pub received_at_ms: i64,
}
